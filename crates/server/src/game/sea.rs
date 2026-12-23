//! What lives in water: fish, squids, and the drowned at night.

use glam::{DVec3, IVec3};
use world::Realm;

use super::{Game, MAX_MONSTERS, NOISE_DISTANCE};
use crate::{
    animals::{Animal, AnimalKind},
    monsters::{Monster, MonsterKind},
};

const SECONDS_BETWEEN_TRIES: f64 = 3.0;
/// Around each player.
const MOST_SWIMMERS: usize = 14;
/// Further than this from everyone, they disappear.
const FORGOTTEN: f64 = 72.0;

impl Game {
    pub(super) fn fill_sea(&mut self, seconds: f64) {
        self.until_fish -= seconds;
        if self.until_fish > 0.0 {
            return;
        }
        self.until_fish = SECONDS_BETWEEN_TRIES;
        let players: Vec<DVec3> = self.players.iter().map(|p| p.body.position).collect();
        self.animals.retain(|animal| {
            let place = animal.body.position;
            !animal.is_passing() || players.iter().any(|p| p.distance(place) < FORGOTTEN)
        });
        for position in players {
            if Realm::at(position.x as i32) != Realm::Overworld {
                continue;
            }
            let luck = self.luck();
            let angle = luck as f64 * 0.01;
            let distance = 18.0 + (luck >> 5) as f64 % 26.0;
            let place = position + DVec3::new(angle.cos(), 0.0, angle.sin()) * distance;
            let Some(place) = self.water_near(place) else {
                continue;
            };
            let around = |other: DVec3| other.distance(position) < NOISE_DISTANCE;
            let monsters = self.monsters.iter().filter(|m| around(m.body.position));
            let can_drown = monsters.count() < MAX_MONSTERS && self.is_dark(place);
            if can_drown && luck.is_multiple_of(4) {
                let id = self.new_id();
                let drowned = Monster::new(id, MonsterKind::Drowned, place);
                let drowned = drowned.with_gear(self.luck());
                self.monsters.push(drowned);
                continue;
            }
            let swimmers = self.animals.iter().filter(|a| a.is_passing());
            if swimmers.filter(|a| around(a.body.position)).count() >= MOST_SWIMMERS {
                continue;
            }
            let (kind, count) = match (luck >> 12) % 4 {
                0 => (AnimalKind::Squid, 1 + (luck >> 14) % 2),
                _ => (AnimalKind::Fish, 2 + (luck >> 14) % 3),
            };
            for i in 0..count {
                let id = self.new_id();
                let place = place + DVec3::new(0.3 * i as f64, 0.0, 0.0);
                // The same ones together.
                self.animals
                    .push(Animal::new(id, kind, place).with_luck(luck >> 9));
            }
        }
    }

    /// Two blocks of water, as close as possible in height.
    fn water_near(&self, position: DVec3) -> Option<DVec3> {
        let block = position.floor().as_ivec3();
        let is_water = |place: &IVec3| {
            self.world.block(*place).is_water() && self.world.block(place + IVec3::Y).is_water()
        };
        (0..24)
            .flat_map(|y| [-y, y])
            .map(|y| block + IVec3::Y * y)
            .find(is_water)
            .map(|place| place.as_dvec3() + DVec3::new(0.5, 0.2, 0.5))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{network::Outbox, save::Save};
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Block, Chunk};

    #[test]
    fn fish_fill_the_sea_and_are_not_saved() {
        let name = format!("ft_minecraft_sea_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        for column in world::columns_around(2) {
            let mut chunks: world::Column =
                std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            chunks[0] = Arc::new(Chunk::filled(Block::Stone));
            chunks[1] = Arc::new(Chunk::filled(Block::Water));
            game.world.columns.insert(column, chunks);
        }
        assert!(game.world.columns.contains_key(&IVec2::ZERO));
        let (outbox, _messages) = Outbox::for_tests();
        game.handle(crate::network::Event::Connected {
            client: 1,
            outbox,
            is_owner: true,
        });
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(crate::network::Event::Message { client: 1, message });
        game.players[0].body.position = DVec3::new(5.5, 64.0, 5.5);
        game.time = world::MORNING;
        for _ in 0..60 {
            game.fill_sea(SECONDS_BETWEEN_TRIES);
        }
        let count = game.animals.len();
        assert!((MOST_SWIMMERS..MOST_SWIMMERS + 4).contains(&count));
        assert!(game.monsters.is_empty(), "nobody drowns in the light");
        game.save();
        let again = Game::new(Save::open(&folder, 1).unwrap());
        assert!(again.animals.is_empty());

        // Everyone left.
        game.players[0].body.position.x += 500.0;
        game.fill_sea(SECONDS_BETWEEN_TRIES);
        assert!(game.animals.is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
