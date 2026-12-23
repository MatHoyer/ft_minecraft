//! Rails, and the minecarts on them. They are boats that nobody rows.

use glam::{DVec3, IVec3};
use protocol::CHEST_SLOTS;
use world::{Motion, Rider};

use super::Game;
use crate::{boats::Boat, pockets::EMPTY};

impl Game {
    /// Joins a new rail to those around.
    pub(super) fn lay_rail(&mut self, rail: IVec3, side: IVec3) {
        // Through `set_block`, for everyone to know.
        let before = self.world.block(rail);
        let changes = world::lay_rail(&mut self.world, rail, side);
        self.world.set_block(rail, before);
        for (place, block) in changes {
            self.set_block(place, block);
        }
    }

    /// Returns whether there was a rail for it.
    pub(super) fn put_cart(&mut self, index: usize, rail: IVec3, has_chest: bool) -> bool {
        if !self.world.block(rail).is_rail() {
            return false;
        }
        let id = self.new_id();
        let position = rail.as_dvec3() + DVec3::new(0.5, 0.1, 0.5);
        let yaw = self.players[index].yaw;
        let mut cart = Boat::new(id, position, yaw, true);
        cart.has_chest = has_chest;
        if has_chest {
            self.chests.insert(cart.trunk(), vec![EMPTY; CHEST_SLOTS]);
        }
        self.boats.push(cart);
        true
    }

    /// Those that were there when the world was closed.
    pub(super) fn load_chest_carts(&mut self) {
        for (position, yaw, stacks) in self.save.load_chest_carts() {
            let mut cart = Boat::new(self.new_id(), position, yaw, true);
            cart.has_chest = true;
            self.chests.insert(cart.trunk(), stacks);
            self.boats.push(cart);
        }
    }

    /// What the minecart in this block holds is there among the chests.
    pub(super) fn trunk_at(&self, place: IVec3) -> Option<IVec3> {
        let is_there = |cart: &&Boat| {
            // Up slopes too.
            let middle = cart.body.position + DVec3::Y * 0.1;
            cart.has_chest && middle.floor().as_ivec3() == place
        };
        self.boats.iter().find(is_there).map(Boat::trunk)
    }

    /// Those that touch go on at the same speed, a bit apart: one can push a
    /// whole train.
    fn bump_carts(&mut self, seconds: f64) {
        const LENGTH: f64 = 1.05;
        const PUSH: f64 = 30.0;
        let is_moving = |cart: &Boat| {
            let chunk = world::split(cart.body.position.floor().as_ivec3()).0;
            cart.is_cart && self.world.chunk(chunk).is_some()
        };
        let carts: Vec<usize> = (0..self.boats.len())
            .filter(|index| is_moving(&self.boats[*index]))
            .collect();
        for (i, first) in carts.iter().enumerate() {
            for second in &carts[i + 1..] {
                // `second` is always further in the list.
                let (before, after) = self.boats.split_at_mut(*second);
                let (a, b) = (&mut before[*first].body, &mut after[0].body);
                let line = b.position - a.position;
                let distance = line.length();
                if distance >= LENGTH {
                    continue;
                }
                let out = line.normalize_or(DVec3::X);
                let closing = (a.velocity - b.velocity).dot(out).max(0.0);
                let push = out * (closing / 2.0 + (LENGTH - distance) * PUSH * seconds);
                a.velocity -= push;
                b.velocity += push;
            }
        }
    }

    pub(super) fn move_carts(&mut self, seconds: f64) {
        const PUSH: f64 = 12.0;
        self.bump_carts(seconds);
        for cart in self.boats.iter_mut().filter(|boat| boat.is_cart) {
            let position = cart.body.position;
            let chunk = world::split(position.floor().as_ivec3()).0;
            if self.world.chunk(chunk).is_none() {
                continue;
            }
            let rider = cart.riders.first();
            let rider = rider.and_then(|id| self.players.iter().find(|p| p.id == *id));
            if rider.is_none() {
                for player in self.players.iter().filter(|p| p.seat.is_none()) {
                    let away = position - player.body.position;
                    if away.y.abs() < 1.0 && away.with_y(0.0).length() < 0.9 {
                        let push = away.with_y(0.0).normalize_or_zero();
                        cart.body.velocity += push * PUSH * seconds;
                    }
                }
            }
            let rider = rider.map(|player| Rider {
                look: player.look(),
                leans: player.leans,
            });
            let body = &mut cart.body;
            let (position, velocity) = (&mut body.position, &mut body.velocity);
            if world::roll(&self.world, position, velocity, rider, seconds) {
                cart.follow_rail(&self.world);
            } else {
                cart.pitch = 0.0;
                cart.body.step(&self.world, Motion::default(), seconds);
            }
            for rider in &cart.riders {
                if let Some(player) = self.players.iter_mut().find(|p| p.id == *rider) {
                    player.body.position = cart.body.position;
                    player.seat = Some(cart.seat(0));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };
    use glam::IVec2;
    use protocol::{Stack, ToServer};
    use std::sync::Arc;
    use world::{Block, Chunk, Column};

    #[test]
    fn a_minecart_takes_someone_along_the_rails() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_carts_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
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
        let pockets = &mut game.players[0].pockets;
        pockets.give(Stack::new(Block::Rail, 30));
        pockets.give(Stack::new(Block::Minecart, 1));

        let rail = |x: i32| IVec3::new(x, 32, 5);
        for x in 3..24 {
            game.players[0].body.position = DVec3::new(x as f64, 32.0, 7.5);
            game.act(
                0,
                ToServer::Place {
                    block: rail(x),
                    slot: 0,
                    against: rail(x) - IVec3::Y,
                    is_high: false,
                },
            );
            assert_ne!(game.world.block(rail(x)), Block::Air);
        }
        assert_eq!(game.world.block(rail(3)), Block::RailEast);
        assert_eq!(game.players[0].pockets.block(0), Some(Block::Rail));
        game.players[0].body.position = DVec3::new(4.5, 32.0, 7.5);
        game.act(0, ToServer::Hold { slot: 1 });
        game.act(
            0,
            ToServer::UseOn {
                block: rail(4) - IVec3::Y,
            },
        );
        assert!(game.boats.is_empty(), "only on rails");
        game.act(0, ToServer::UseOn { block: rail(4) });
        assert_eq!(game.boats.len(), 1);
        assert_eq!(game.players[0].in_hand(), Block::Air);

        // Walking into it is enough to move it.
        game.players[0].body.position = DVec3::new(4.0, 32.0, 5.5);
        game.move_boats(0.05);
        assert!(game.boats[0].body.velocity.x > 0.0);
        game.boats[0].body.velocity = DVec3::ZERO;

        let target = game.boats[0].id;
        game.act(0, ToServer::Use { target });
        assert_eq!(game.boats[0].riders, [1]);
        // It goes where they look, not where their game says.
        let look = |x: f64| ToServer::Move {
            position: DVec3::new(x, 32.0, 5.5),
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
        };
        game.act(0, look(9.0));
        assert!(game.boats[0].body.position.x < 5.0);
        game.act(0, ToServer::Lean { forward: true });
        for _ in 0..20 * 4 {
            game.act(0, look(0.0));
            game.move_boats(0.05);
        }
        let cart = &game.boats[0];
        assert!(cart.body.position.x > 9.0, "{}", cart.body.position);
        assert_eq!(game.players[0].body.position, cart.body.position);
        assert!((cart.yaw.sin().abs() - 1.0).abs() < 0.01, "{}", cart.yaw);

        let there = cart.body.position;
        // A rail that sees it, with a lamp beside it.
        let under = world::rail_under(&game.world, there).unwrap();
        let lamp = under + IVec3::Z;
        game.set_block(under, Block::DetectorRailEast);
        game.set_block(lamp, Block::RedstoneLamp);
        for is_there in [true, false] {
            game.boats[0].body.position = there + DVec3::X * if is_there { 0.0 } else { 3.0 };
            (0..10).for_each(|_| game.tick_circuits(0.05));
            assert_eq!(game.world.block(lamp).is_on(), is_there);
        }
        game.boats[0].body.position = there;
        game.save();
        let saved = Game::new(Save::open(&folder, 1).unwrap());
        assert!(saved.boats.len() == 1 && saved.boats[0].is_cart);
        assert_eq!(saved.boats[0].body.position, there);
        drop(saved);
        game.act(0, ToServer::Leave {});
        assert!(game.players[0].seat.is_none());
        assert!(game.break_boat(target));
        assert_eq!(game.items[0].stack.block, Block::Minecart);
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_minecart_pushes_a_train() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_bumps_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        for x in 0..32 {
            game.set_block(IVec3::new(x, 32, 5), Block::RailEast);
        }
        // Two that wait, and one that comes fast. Another is in no loaded place.
        for (id, x) in [(1, 10.0), (2, 11.1), (3, 4.0), (4, 900.0), (5, 900.0)] {
            let position = DVec3::new(x, 32.1, 5.5);
            game.boats.push(Boat::new(id, position, 0.0, true));
        }
        game.boats[2].body.velocity.x = 8.0;
        let places = |game: &Game| [2, 0, 1].map(|i| game.boats[i].body.position.x);
        for _ in 0..20 * 3 {
            game.move_carts(0.05);
            let [pusher, first, second] = places(&game);
            assert!(pusher < first && first < second, "never through another");
        }
        let [pusher, first, second] = places(&game);
        assert!(first > 11.0 && second > 12.5, "{first} {second}");
        assert!(first - pusher > 0.8 && second - first > 0.8);
        assert_eq!(game.boats[3].body.velocity, DVec3::ZERO);
        // Head on, they stop.
        game.boats.truncate(2);
        for (index, x, speed) in [(0, 8.0, 6.0), (1, 14.0, -6.0)] {
            let body = &mut game.boats[index].body;
            (body.position.x, body.velocity) = (x, DVec3::X * speed);
        }
        for _ in 0..20 * 3 {
            game.move_carts(0.05);
        }
        let [left, right] = [0, 1].map(|i| game.boats[i].body.position.x);
        assert!(left < right && left > 8.0 && right < 14.0, "{left} {right}");
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn hoppers_fill_and_empty_minecarts() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_trains_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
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
        game.players[0].body.position = DVec3::new(8.5, 34.0, 10.5);

        // A hopper over the rail, one under it, and a chest at the bottom.
        let rail = IVec3::new(10, 34, 10);
        let (above, below) = (rail + IVec3::Y, rail - IVec3::Y);
        let bottom = below - IVec3::Y;
        for (place, block) in [
            (bottom, Block::Chest),
            (below, Block::Hopper),
            (rail, Block::DetectorRail),
        ] {
            game.set_block(place, block);
            game.fill_chest(place);
        }
        assert!(game.world.is_held(rail), "rails go over hoppers");
        game.players[0]
            .pockets
            .give(Stack::new(Block::ChestMinecart, 1));
        game.act(0, ToServer::UseOn { block: rail });
        let (cart, trunk) = (game.boats[0].id, game.boats[0].trunk());
        game.set_block(above, Block::Hopper);
        game.fill_chest(above);
        // Without the one below, it stays full.
        game.set_block(below - IVec3::X, Block::RedstoneTorch);
        game.chests.get_mut(&above).unwrap()[0] = Stack::new(Block::Coal, 3);
        for _ in 0..20 * 2 {
            game.tick_hoppers(0.05);
        }
        assert_eq!(game.chests[&trunk][0], Stack::new(Block::Coal, 3));

        // Someone looks into it, and nobody sits in it.
        game.act(0, ToServer::Use { target: cart });
        assert!(game.players[0].seat.is_none());
        assert_eq!(game.players[0].pockets.chest()[0].count, 3);
        game.save();
        let other = Game::new(Save::open(&folder, 1).unwrap());
        let saved = other.boats[0].trunk();
        assert_eq!(other.chests[&saved][0].count, 3);
        assert_eq!(other.chests.len(), game.chests.len());
        drop(other);

        game.set_block(below - IVec3::X, Block::Air);
        for _ in 0..20 * 3 {
            game.tick_hoppers(0.05);
        }
        assert_eq!(game.chests[&bottom][0].count, 3);
        assert_eq!(game.players[0].pockets.chest()[0].count, 0);

        // Broken, it gives back everything.
        game.chests.get_mut(&trunk).unwrap()[26] = Stack::new(Block::Coal, 9);
        game.items.clear();
        assert!(game.break_boat(cart));
        let left = game.items.iter().map(|item| item.stack.clone());
        let left: Vec<Stack> = left.collect();
        let whole = [
            Stack::new(Block::Coal, 9),
            Stack::new(Block::ChestMinecart, 1),
        ];
        assert_eq!(left, whole);
        assert!(!game.chests.contains_key(&trunk));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
