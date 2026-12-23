//! Rain, snow and storms: the same everywhere, but nothing falls on dry lands.

use glam::{DVec3, IVec3};
use protocol::ToClient;
use world::{Block, Realm, WORLD_HEIGHT, World};
use worldgen::{Fall, Generator};

use super::Game;
use crate::{
    animals::AnimalKind,
    monsters::{Monster, MonsterKind},
    nature,
};

/// How long each weather lasts: at least, and at most that much more.
const SECONDS_CLEAR: (f64, u32) = (1200.0, 4800);
const SECONDS_WET: (f64, u32) = (400.0, 600);
/// On average, for each player.
const SECONDS_BETWEEN_BOLTS: f64 = 15.0;
/// How far from players snow settles, and in how many places per second. About
/// the pace of Minecraft.
const REACH_OF_SNOW: i32 = 128;
const FLAKES: f64 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub rains: bool,
    /// Never without rain.
    pub thunders: bool,
    /// Seconds before it changes.
    pub left: f64,
}

impl Weather {
    pub fn clear() -> Self {
        Self {
            rains: false,
            thunders: false,
            left: SECONDS_CLEAR.0,
        }
    }

    /// Whether rain or snow reaches this place.
    pub fn falls_on(&self, world: &World, generator: &Generator, place: IVec3) -> Fall {
        if !self.rains || Realm::at(place.x) != Realm::Overworld || !world.sees_sky(place) {
            return Fall::Nothing;
        }
        generator.surface(place.x, place.z).biome.fall(place.y)
    }

    pub fn message(&self) -> ToClient {
        ToClient::Weather {
            rains: self.rains,
            thunders: self.thunders,
        }
    }
}

impl Game {
    pub(super) fn is_rained_on(&self, place: IVec3) -> bool {
        self.weather.falls_on(&self.world, &self.generator, place) == Fall::Rain
    }

    pub(super) fn set_weather(&mut self, rains: bool, thunders: bool) {
        let (least, more) = if rains { SECONDS_WET } else { SECONDS_CLEAR };
        self.weather = Weather {
            rains,
            thunders: rains && thunders,
            left: least + (self.luck() % more) as f64,
        };
        for player in &mut self.players {
            player.send(self.weather.message());
        }
    }

    pub(super) fn tick_weather(&mut self, seconds: f64) {
        self.weather.left -= seconds;
        if self.weather.left <= 0.0 {
            let is_storm = self.luck().is_multiple_of(4);
            self.set_weather(!self.weather.rains, is_storm);
        }
        if self.weather.rains {
            self.settle_snow((FLAKES * seconds) as u32);
        }
        if !self.weather.thunders {
            return;
        }
        for index in 0..self.players.len() {
            let chance = (SECONDS_BETWEEN_BOLTS / seconds) as u32;
            if !self.luck().is_multiple_of(chance.max(1)) {
                continue;
            }
            let luck = self.luck();
            let part = |shift: u32| ((luck >> shift) % 128) as i32 - 64;
            let near = self.players[index].body.position.floor().as_ivec3();
            self.strike_lightning(near.x + part(0), near.z + part(8));
        }
    }

    /// The free place above the highest block there.
    fn top(&self, x: i32, z: i32) -> Option<IVec3> {
        let column = (0..WORLD_HEIGHT).rev().map(|y| IVec3::new(x, y, z));
        let is_free = |place: &IVec3| self.world.block(*place) == Block::Air;
        column
            .take_while(is_free)
            .last()
            .filter(|place| place.y > 0)
    }

    /// In a few places picked around each player, where it is cold.
    fn settle_snow(&mut self, flakes: u32) {
        for index in 0..self.players.len() {
            let near = self.players[index].body.position.floor().as_ivec3();
            for _ in 0..flakes {
                let luck = self.luck();
                let part = |shift: u32| {
                    ((luck >> shift) % (2 * REACH_OF_SNOW as u32)) as i32 - REACH_OF_SNOW
                };
                let (x, z) = (near.x + part(0), near.z + part(12));
                // Most lands are too warm: no need to look for their top.
                if self.generator.surface(x, z).biome.fall(WORLD_HEIGHT) != Fall::Snow {
                    continue;
                }
                let Some(place) = self.top(x, z) else {
                    continue;
                };
                let ground = self.world.block(place - IVec3::Y);
                let (at, cold) = match ground {
                    Block::Water => (place - IVec3::Y, Block::Ice),
                    _ => (place, Block::SnowLayer),
                };
                if (ground.is_ground() || ground.is_leaves() || ground == Block::Water)
                    && ground != Block::Snow
                    && self.weather.falls_on(&self.world, &self.generator, place) == Fall::Snow
                    && !nature::is_warm(&self.world, place)
                {
                    self.set_block(at, cold);
                }
            }
        }
    }

    /// On the highest block there, if rain or snow falls on it.
    pub(super) fn strike_lightning(&mut self, x: i32, z: i32) {
        const REACH: f64 = 3.0;
        const DAMAGE: u8 = 5;
        let Some(top) = self.top(x, z) else {
            return;
        };
        let falls = self.weather.falls_on(&self.world, &self.generator, top);
        if falls == Fall::Nothing {
            return;
        }
        let place = top.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        for player in &mut self.players {
            player.send(ToClient::Lightning { position: place });
        }
        if self.world.block(top - IVec3::Y).is_opaque() {
            self.set_block(top, Block::Fire);
        }
        // Villagers and pigs come out of it changed.
        for index in (0..self.animals.len()).rev() {
            let animal = &self.animals[index];
            let position = animal.body.position;
            let changed = match animal.kind {
                AnimalKind::Pig => MonsterKind::Piglin,
                kind if kind.job().is_some() => MonsterKind::Witch,
                _ => continue,
            };
            if position.distance(place) < REACH {
                self.animals.swap_remove(index);
                let id = self.new_id();
                self.monsters.push(Monster::new(id, changed, position));
            }
        }
        let is_near = |position: DVec3| position.distance(place) < REACH;
        for monster in &mut self.monsters {
            monster.is_charged |=
                monster.kind == MonsterKind::Creeper && is_near(monster.body.position);
        }
        let monsters = self.monsters.iter().map(|m| (m.id, m.body.position));
        let animals = self.animals.iter().map(|a| (a.id, a.body.position));
        let hurt: Vec<u32> = monsters
            .chain(animals)
            .filter(|(_, position)| is_near(*position))
            .map(|(id, _)| id)
            .collect();
        for id in hurt {
            self.strike(id, DAMAGE, place);
        }
        for index in 0..self.players.len() {
            if is_near(self.players[index].body.position) {
                self.hurt_player(index, DAMAGE, place);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        animals::Animal,
        network::{Event, Outbox},
        save::Save,
    };
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column, DAY_SECONDS, MORNING};

    #[test]
    fn snow_settles_melts_and_is_dug() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_snow_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        let is_cold = |column: &IVec2| {
            (0..4).all(|i| {
                let place = *column * 32 + IVec2::new(i % 2, i / 2) * 31;
                game.generator.surface(place.x, place.y).biome.fall(128) == Fall::Snow
            })
        };
        let at = (0..40_000).map(|i| IVec2::new(i % 200, i / 200));
        let at = at.into_iter().find(is_cold).unwrap();
        let column: Column = std::array::from_fn(|y| {
            Arc::new(Chunk::filled(if y < 4 { Block::Stone } else { Block::Air }))
        });
        game.world.columns.insert(at, column);
        let ground = IVec3::new(at.x * 32 + 16, 127, at.y * 32 + 16);
        let up = IVec3::Y;
        let (outbox, _messages) = Outbox::for_tests();
        let connected = Event::Connected {
            client: 1,
            outbox,
            is_owner: true,
        };
        game.handle(connected);
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message { client: 1, message });
        game.players[0].body.position = ground.as_dvec3() + DVec3::Y;

        let (puddle, tree) = (ground + IVec3::Z * 4, ground + IVec3::Z * 6);
        game.set_block(puddle, Block::Water);
        game.set_block(tree, Block::SequoiaLeaves);
        // Under a roof, and beside a torch.
        let (roofed, torch) = (ground + up + IVec3::X * 3, ground + up - IVec3::X * 3);
        game.set_block(roofed + up * 2, Block::Stone);
        game.set_block(torch, Block::Torch);
        let is_snowy = |game: &Game, place| game.world.block(place) == Block::SnowLayer;
        game.settle_snow(200_000);
        assert!(!is_snowy(&game, ground + up), "the weather is clear");
        game.set_weather(true, false);
        // Luck decides where: enough for nearly every place of the square.
        game.settle_snow(400_000);
        let square = (0..1024).map(|i| IVec3::new(at.x * 32 + i % 32, 128, at.y * 32 + i / 32));
        let count = square.filter(|place| is_snowy(&game, *place)).count();
        assert!(count > 900, "{count}");
        assert_eq!(game.world.block(puddle), Block::Ice);
        assert!(is_snowy(&game, tree + up) && game.world.is_held(tree + up));
        assert_eq!(nature::change(&game.world, puddle, 0), None);
        game.break_block(puddle, &protocol::Stack::new(Block::WoodPickaxe, 1));
        assert_eq!(game.world.block(puddle), Block::Water);
        assert!(is_snowy(&game, roofed + up * 3) && !is_snowy(&game, torch + IVec3::X));

        let place = ground + up * 1 + IVec3::Z * 5;
        game.set_block(place, Block::SnowLayer3);
        assert_eq!(nature::change(&game.world, place, 0), None);
        game.set_block(place + IVec3::X, Block::Torch);
        let melted = Some((place, Block::Air));
        assert_eq!(nature::change(&game.world, place, 0), melted);
        // Only shovels get something out of it.
        for (tool, count) in [(Block::Air, 0), (Block::WoodShovel, 3)] {
            game.set_block(place, Block::SnowLayer3);
            game.break_block(place, &protocol::Stack::new(tool, 1));
            let balls = game.items.iter().map(|item| item.stack.count);
            assert_eq!(balls.sum::<u32>(), count);
        }
        // A snowball pushes.
        let zombie = Monster::new(
            900,
            MonsterKind::Zombie,
            ground.as_dvec3() + DVec3::new(4.5, 1.0, 0.5),
        );
        let health = zombie.health();
        game.monsters.push(zombie);
        let from = ground.as_dvec3() + DVec3::new(1.5, 2.0, 0.5);
        game.shoot(crate::shots::ShotKind::Snowball, from, DVec3::X * 30.0, 1);
        for _ in 0..5 {
            game.move_shots(0.05);
        }
        assert!(game.shots.is_empty() && game.monsters[0].health() == health);
        assert!(game.monsters[0].body.velocity.x > 0.0);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn rain_puts_out_fires_and_storms_strike() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_weather_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 42).unwrap());
        // Somewhere it rains.
        let far = (0..500).map(|i| IVec2::new(i, 0));
        let is_wet = |column: &IVec2| {
            let place = *column * world::CHUNK_SIZE;
            let ends = [place, place + 31].map(|p| game.generator.surface(p.x, p.y).biome);
            ends.iter().all(|biome| biome.fall(33) == Fall::Rain)
        };
        let at = far.into_iter().find(is_wet).unwrap();
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(at, column);
        let corner = IVec3::new(at.x, 0, at.y) * world::CHUNK_SIZE;
        let ground = corner + IVec3::new(5, 31, 5);
        let up = IVec3::Y;

        let (outbox, _messages) = Outbox::for_tests();
        game.handle(Event::Connected {
            client: 1,
            outbox,
            is_owner: true,
        });
        let message = ToServer::Join {
            version: protocol::VERSION,
            name: "Bob".into(),
        };
        game.handle(Event::Message { client: 1, message });
        game.players[0].body.position = ground.as_dvec3() + DVec3::new(9.5, 1.0, 9.5);

        game.time = MORNING;
        // Away from the roof below.
        let dark = |game: &Game| game.is_dark(ground.as_dvec3() + DVec3::new(3.5, 1.0, 0.5));
        assert!(!game.is_rained_on(ground + up));
        game.act(
            0,
            ToServer::Say {
                text: "/weather thunder".into(),
            },
        );
        assert!(game.is_rained_on(ground + up) && dark(&game));
        game.set_block(ground + up * 3, Block::Stone);
        assert!(!game.is_rained_on(ground + up), "a roof");
        game.act(
            0,
            ToServer::Say {
                text: "/weather rain".into(),
            },
        );
        assert!(game.weather.rains && !game.weather.thunders && !dark(&game));

        // Planks would burn for long.
        let planks = ground + IVec3::X * 4;
        game.set_block(planks, Block::Planks);
        game.set_block(planks + up, Block::Fire);
        for _ in 0..20 * 12 {
            game.tick_fires(0.05);
        }
        assert_eq!(game.world.block(planks + up), Block::Air);

        let place = (ground + up).as_dvec3() + DVec3::new(6.5, 0.0, 0.5);
        for (id, kind) in [(50, AnimalKind::Farmer), (51, AnimalKind::Pig)] {
            game.animals.push(Animal::new(id, kind, place));
        }
        game.monsters
            .push(Monster::new(52, MonsterKind::Creeper, place));
        game.strike_lightning(ground.x + 6, ground.z);
        assert_eq!(game.world.block(ground + up + IVec3::X * 6), Block::Fire);
        assert!(game.animals.is_empty() && game.monsters.len() == 3);
        let charged = game.monsters.iter().filter(|m| m.is_charged);
        assert_eq!(charged.map(|m| m.id).collect::<Vec<_>>(), [52]);

        // It is kept, ends by itself, and sleeping ends it too.
        game.save();
        assert_eq!(game.save.load_weather(), game.weather);
        game.tick_weather(1001.0);
        assert!(!game.weather.rains);
        game.tick_weather(6001.0);
        assert!(game.weather.rains);
        game.time = DAY_SECONDS * 0.7;
        game.players[0].asleep = Some(game.players[0].body.position);
        game.sleep();
        assert!(!game.weather.rains && !world::is_night(game.time));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
