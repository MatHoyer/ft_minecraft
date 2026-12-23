//! Bees go from flowers to their hive, which fills up with honey. They sting
//! those who take it, unless a campfire smokes under it.

use glam::{DVec3, IVec3};
use protocol::{Noise, Stack};
use world::{Block, Effect};

use super::{Game, column_of};
use crate::animals::{Animal, AnimalKind};

const BEES_PER_HIVE: usize = 3;
const SECONDS_ON_FLOWER: f64 = 5.0;
const SECONDS_BETWEEN_FLOWERS: f64 = 40.0;
/// On average, for a hive to be full.
const TRIPS: u32 = 5;
/// How far they hear that someone took honey.
const HEARING: f64 = 20.0;
const SMOKE: i32 = 5;

impl Game {
    /// Those of a new nest.
    pub(super) fn settle_bees(&mut self, nest: IVec3) {
        if !self.world.block(nest).is_hive() {
            return;
        }
        for _ in 0..BEES_PER_HIVE {
            let id = self.new_id();
            let mut bee = Animal::new(id, AnimalKind::Bee, door(self.world.block(nest), nest));
            bee.home = nest.as_dvec3() + 0.5;
            self.animals.push(bee);
        }
    }

    /// Decides where each bee goes.
    pub(super) fn tend_bees(&mut self, seconds: f64) {
        let rests = world::is_night(self.time) || self.weather.rains;
        let mut filled = Vec::new();
        for index in 0..self.animals.len() {
            let bee = &self.animals[index];
            let place = bee.body.position;
            if bee.kind != AnimalKind::Bee || !self.world.columns.contains_key(&column_of(place)) {
                continue;
            }
            let home = bee.home.floor().as_ivec3();
            let hive = self.world.block(home);
            // Not all together, and not all the time.
            let looks = bee.flower.is_none() && bee.is_time(1.0, seconds);
            let found = match looks {
                true => {
                    let luck = self.luck();
                    self.smell(place.floor().as_ivec3(), luck, |at, block| {
                        match hive.is_hive() {
                            true => block.is_flower(),
                            false => block.is_hive() && self.has_room(at),
                        }
                    })
                }
                false => None,
            };
            let bee = &mut self.animals[index];
            bee.is_inside = false;
            bee.way = DVec3::ZERO;
            if bee.enemy.is_some() || bee.lead.is_some() {
                continue;
            }
            if !hive.is_hive() {
                if let Some(hive) = found {
                    bee.home = hive.as_dvec3() + 0.5;
                }
            } else if rests || bee.has_pollen {
                bee.flower = None;
                bee.way = door(hive, home);
                if bee.way.distance(place) < 0.7 {
                    bee.is_inside = rests;
                    if std::mem::take(&mut bee.has_pollen) {
                        bee.doubt = -SECONDS_BETWEEN_FLOWERS;
                        filled.push(home);
                    }
                }
            } else if let Some(flower) = bee.flower {
                bee.way = flower.as_dvec3() + DVec3::new(0.5, 0.4, 0.5);
                if !self.world.block(flower).is_flower() {
                    bee.flower = None;
                } else if bee.way.distance(place) < 0.7 {
                    bee.doubt += seconds;
                    if bee.doubt > SECONDS_ON_FLOWER {
                        bee.has_pollen = true;
                    }
                }
            } else {
                bee.doubt = (bee.doubt + seconds).min(0.0);
                bee.flower = found.filter(|_| bee.doubt >= 0.0);
            }
        }
        for hive in filled {
            let full = self.world.block(hive).with_honey(true);
            if let Some(full) = full.filter(|_| self.luck().is_multiple_of(TRIPS)) {
                self.set_block(hive, full);
            }
        }
    }

    /// A block among many picked around a place, if one of them is wanted.
    fn smell(
        &self,
        around: IVec3,
        luck: u32,
        is_wanted: impl Fn(IVec3, Block) -> bool,
    ) -> Option<IVec3> {
        const TRIES: u32 = 100;
        let picked = (0..TRIES).map(|i| {
            let mixed = (luck ^ i << 16).wrapping_mul(0x9e37_79b9);
            let mixed = (mixed ^ mixed >> 15).wrapping_mul(0x2c1b_3c6d);
            let pick = |shift: u32, count: u32| (mixed >> shift & 0xff) as i32 % count as i32;
            around + IVec3::new(pick(0, 17) - 8, pick(8, 7) - 3, pick(16, 17) - 8)
        });
        let mut wanted = picked.filter(|place| is_wanted(*place, self.world.block(*place)));
        wanted.next()
    }

    fn has_room(&self, hive: IVec3) -> bool {
        let is_there =
            |bee: &&Animal| bee.kind == AnimalKind::Bee && bee.home.floor().as_ivec3() == hive;
        self.animals.iter().filter(is_there).count() < BEES_PER_HIVE
    }

    /// With shears or a bottle.
    pub(super) fn take_honey(&mut self, index: usize, hive: IVec3) {
        let Some(empty) = self.world.block(hive).with_honey(false) else {
            return;
        };
        self.set_block(hive, empty);
        self.make_noise(Noise::Squish {}, hive.as_dvec3() + 0.5);
        if self.players[index].in_hand() == Block::Shears {
            let front = door(empty, hive);
            self.drop(Block::Honeycomb, 3, front);
            self.use_tool(index, 1);
        } else {
            let player = &mut self.players[index];
            player.take_from_hand();
            let left = player.pockets.give(Stack::new(Block::HoneyBottle, 1));
            player.send_inventory();
            self.throw(index, left);
        }
        self.anger_bees(hive);
    }

    /// Against the closest player, for what happened to this hive.
    pub(super) fn anger_bees(&mut self, hive: IVec3) {
        let is_smoked =
            (1..=SMOKE).any(|y| self.world.block(hive - IVec3::Y * y) == Block::Campfire);
        let place = hive.as_dvec3() + 0.5;
        let far = |at: DVec3| at.distance(place);
        let players = self.players.iter().filter(|player| !player.creative);
        let culprit = players
            .map(|player| (player.id, far(player.body.position)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, distance)| *distance < HEARING);
        let Some((culprit, _)) = culprit.filter(|_| !is_smoked) else {
            return;
        };
        for bee in &mut self.animals {
            if bee.kind == AnimalKind::Bee && !bee.is_young() && far(bee.body.position) < HEARING {
                bee.enemy = Some(culprit);
                bee.is_inside = false;
            }
        }
    }

    /// Bees only sting once: it poisons, and they die.
    pub(super) fn lose_sting(&mut self, bee: u32, target: u32) {
        let mut animals = self.animals.iter_mut();
        let bee = animals.find(|animal| animal.id == bee && animal.kind == AnimalKind::Bee);
        let Some(bee) = bee else {
            return;
        };
        bee.health = 0;
        if let Some(index) = self.players.iter().position(|player| player.id == target) {
            self.affect(index, Effect::Poison, world::PLAIN, 0.22);
        }
    }
}

/// In front of a hive.
fn door(hive: Block, place: IVec3) -> DVec3 {
    place.as_dvec3() + DVec3::new(0.5, 0.25, 0.5) + hive.facing().as_dvec3() * 0.9
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column, DAY_SECONDS, MORNING};

    #[test]
    fn bees_make_honey_and_defend_it() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_bees_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Grass));
        for x in 0..2 {
            game.world.columns.insert(IVec2::new(x, 0), column.clone());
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
        let hive = IVec3::new(16, 33, 16);
        game.players[0].body.position = DVec3::new(16.5, 32.0, 18.5);
        game.world
            .set_block(hive, Block::Beehive.facing_to(IVec3::Z));
        for x in 12..20 {
            game.world
                .set_block(IVec3::new(x, 32, 20), Block::RedFlower);
        }
        game.weather.rains = false;
        game.time = MORNING;
        game.settle_bees(hive);
        assert_eq!(game.animals.len(), BEES_PER_HIVE);
        assert!(!game.has_room(hive));
        let wait = |game: &mut Game, seconds: u32| {
            for _ in 0..20 * seconds {
                game.move_animals(0.05);
            }
        };
        let mut minutes = 0;
        while !game.world.block(hive).has_honey() {
            wait(&mut game, 60);
            minutes += 1;
            assert!(minutes < 40, "no honey");
        }

        // They go in for the night.
        game.time = DAY_SECONDS * 0.75;
        wait(&mut game, 30);
        assert!(game.animals.iter().all(|bee| bee.is_inside));
        game.time = MORNING;
        wait(&mut game, 1);
        assert!(!game.animals.iter().any(|bee| bee.is_inside));

        // Smoke keeps them quiet.
        let health = game.players[0].health;
        game.world.set_block(hive - IVec3::Y, Block::Campfire);
        game.players[0].pockets.give(Stack::new(Block::Shears, 1));
        game.act(0, ToServer::UseOn { block: hive });
        assert!(
            game.items
                .iter()
                .any(|item| item.stack.block == Block::Honeycomb)
        );
        assert!(!game.world.block(hive).has_honey());
        wait(&mut game, 5);
        assert_eq!(game.players[0].health, health);

        game.world.set_block(hive - IVec3::Y, Block::Air);
        let full = Block::FullBeehive.facing_to(IVec3::Z);
        game.world.set_block(hive, full);
        game.act(0, ToServer::UseOn { block: hive });
        wait(&mut game, 10);
        assert!(game.players[0].health < health);
        assert!(game.players[0].effects.level(Effect::Poison) > 0);
        assert!(game.animals.len() < BEES_PER_HIVE, "they die");

        // One without a home finds this hive.
        game.animals.clear();
        let far = DVec3::new(20.5, 33.0, 12.5);
        game.animals.push(Animal::new(900, AnimalKind::Bee, far));
        wait(&mut game, 90);
        assert_eq!(game.animals[0].home, hive.as_dvec3() + 0.5);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
