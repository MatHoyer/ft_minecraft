//! Rails, and the minecarts on them. They are boats that nobody rows.

use glam::{DVec3, IVec3};
use world::{Motion, Rider};

use super::Game;
use crate::boats::Boat;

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
    pub(super) fn put_cart(&mut self, index: usize, rail: IVec3) -> bool {
        if !self.world.block(rail).is_rail() {
            return false;
        }
        let id = self.new_id();
        let position = rail.as_dvec3() + DVec3::new(0.5, 0.1, 0.5);
        let yaw = self.players[index].yaw;
        self.boats.push(Boat::new(id, position, yaw, true));
        true
    }

    // shortcut: carts go through each other, until someone wants trains.
    pub(super) fn move_carts(&mut self, seconds: f64) {
        const PUSH: f64 = 12.0;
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
}
