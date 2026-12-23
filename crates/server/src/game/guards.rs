//! Shulkers: they guard the cities of the End.

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use world::{Effect, Realm};
use worldgen::City;

use super::Game;
use crate::{
    monsters::{Monster, MonsterKind},
    shots::{Shot, ShotKind},
};

/// They appear when someone is this close.
const NEAR: f64 = 48.0;
const SECONDS_BETWEEN_LOOKS: f64 = 1.0;
const SECONDS_UP: f32 = 10.0;

impl Game {
    /// Puts those who are missing back in their place, unless someone killed them.
    pub(super) fn call_guards(&mut self, seconds: f64) {
        self.until_guards -= seconds;
        if self.until_guards > 0.0 {
            return;
        }
        self.until_guards = SECONDS_BETWEEN_LOOKS;
        let players = self.players.iter().map(|player| player.body.position);
        let players: Vec<DVec3> = players
            .filter(|place| Realm::at(place.x as i32) == Realm::End)
            .collect();
        let mut places = Vec::new();
        for player in &players {
            let column = world::split(player.floor().as_ivec3()).0.xz();
            for i in 0..9 {
                // The city of the next square can be close too.
                let beside = column + (IVec2::new(i % 3, i / 3) - 1) * 2;
                if let Some(city) = City::near(self.save.seed, beside) {
                    places.extend(city.guards());
                }
            }
        }
        for place in places {
            let feet = place.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
            let is_near = players.iter().any(|player| player.distance(feet) < NEAR);
            let is_there = self.monsters.iter().any(|monster| {
                monster.kind == MonsterKind::Shulker && monster.body.position == feet
            });
            // Places that aren't loaded are solid.
            if is_near
                && !is_there
                && !self.dead_guards.contains(&place)
                && !self.world.is_solid(place)
            {
                let id = self.new_id();
                let guard = Monster::new(id, MonsterKind::Shulker, feet);
                self.monsters.push(guard);
            }
        }
    }

    pub(super) fn shoot_bullet(&mut self, from: DVec3, player: usize, owner: u32) {
        let up = DVec3::Y * 4.0;
        self.shoot(ShotKind::Bullet, from + DVec3::Y * 1.1, up, owner);
        if let Some(shot) = self.shots.last_mut() {
            shot.target = self.players[player].id;
        }
    }

    /// Bullets turn toward who they are for.
    pub(super) fn guide(&self, shot: &mut Shot, seconds: f64) {
        let target = self.players.iter().find(|player| player.id == shot.target);
        if let Some(player) = target.filter(|_| shot.kind == ShotKind::Bullet) {
            shot.follow(player.body.position + DVec3::Y, seconds);
        }
    }

    /// Up, for a while.
    pub(super) fn lift(&mut self, id: u32) {
        let player = self.players.iter_mut().find(|player| player.id == id);
        if let Some(player) = player.filter(|player| !player.creative) {
            player.effects.add(Effect::Levitation, 1, SECONDS_UP);
            player.send_effects();
        }
    }

    pub(super) fn remember_guard(&mut self, position: DVec3) {
        let place: IVec3 = position.floor().as_ivec3();
        self.dead_guards.insert(place);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use protocol::ToServer;
    use world::Block;

    #[test]
    fn shulkers_lift_us_and_stay_dead() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_guards_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let far = IVec2::new((Realm::End.center() + 3000) / world::CHUNK_SIZE, 0);
        let city = world::columns_around(6)
            .into_iter()
            .find_map(|square| City::near(42, far + square * 16))
            .unwrap();
        let home = world::split(city.center).0.xz();
        for side in world::columns_around(2) {
            let column = game.generator.column(home + side);
            game.world.columns.insert(home + side, column);
        }
        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: false,
        });
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message { client: 1, message });
        let guard = city.guards()[0];
        let feet = guard.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        let inside = city.center.with_y(guard.y).as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        game.players[0].body.position = inside;
        game.call_guards(2.0);
        let count = game.monsters.len();
        assert!(count >= 3, "{count}");
        game.call_guards(2.0);
        assert_eq!(game.monsters.len(), count, "twice");
        game.monsters.retain(|m| m.body.position == feet);
        assert_eq!(game.monsters.len(), 1);

        for _ in 0..20 * 8 {
            game.move_monsters(0.05);
            game.move_shots(0.05);
        }
        let player = &game.players[0];
        assert!(player.effects.level(Effect::Levitation) > 0);
        assert!(player.health < 20 && player.health > 5, "{}", player.health);
        assert_eq!(game.monsters[0].body.position, feet);

        let mut hits = 0;
        while !game.monsters.is_empty() {
            let id = game.monsters[0].id;
            game.strike(id, 8, inside);
            game.move_monsters(0.05);
            hits += 1;
            assert!(hits < 30);
        }
        assert!(hits > 3, "{hits}");
        game.monsters.clear();
        game.call_guards(2.0);
        let is_back = |game: &Game| game.monsters.iter().any(|m| m.body.position == feet);
        assert!(!is_back(&game));
        game.save();
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        assert!(game.dead_guards.contains(&guard));
        assert_eq!(game.world.block(guard), Block::Air);
        game.call_guards(2.0);
        assert!(!is_back(&game));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
