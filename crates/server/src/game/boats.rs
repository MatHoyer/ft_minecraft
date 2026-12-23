//! Getting in and out of boats, and where they go.

use glam::{DVec3, IVec3};
use protocol::{NO_TARGET, Noise, REACH, ToClient};
use world::columns_around;

use super::{Game, Item};
use crate::{boats::Boat, pockets::Window};

/// Someone further than this from their boat was moved out of it.
const FURTHEST_RIDER: f64 = 2.0;

impl Game {
    /// On water, or on the ground. Returns whether there was room for it.
    pub(super) fn put_boat(&mut self, index: usize, place: IVec3) -> bool {
        let block = self.world.block(place);
        let height = match block.is_water() {
            true => 0.76,
            false if block.is_opaque() => 1.0,
            false => return false,
        };
        let above = self.world.block(place + IVec3::Y);
        if above.is_solid() || above.is_liquid() {
            return false;
        }
        let id = self.new_id();
        let position = place.as_dvec3() + DVec3::new(0.5, height, 0.5);
        let yaw = self.players[index].yaw;
        self.boats.push(Boat::new(id, position, yaw, false));
        true
    }

    /// Returns whether it is a boat, with room or not.
    pub(super) fn board(&mut self, index: usize, target: u32) -> bool {
        let Some(boat) = self.boats.iter_mut().find(|boat| boat.id == target) else {
            return false;
        };
        let player = &mut self.players[index];
        let is_close = player.eyes().distance(boat.body.position) < REACH + 1.5;
        if is_close && boat.has_chest {
            let trunk = boat.trunk();
            player.pockets.window = Window::Chest(trunk, None);
            self.show_chest(trunk);
        } else if is_close && player.seat.is_none() && boat.riders.len() < boat.seats() {
            boat.riders.push(player.id);
            player.body.position = boat.body.position;
            player.gliding = false;
            self.seat(target);
        }
        true
    }

    /// Tells everyone in it which place they have.
    fn seat(&mut self, boat: u32) {
        let Some(boat) = self.boats.iter().find(|b| b.id == boat) else {
            return;
        };
        for (place, rider) in boat.riders.iter().enumerate() {
            if let Some(player) = self.players.iter_mut().find(|p| p.id == *rider) {
                player.seat = Some(boat.seat(place));
                player.leans = false;
                player.send(ToClient::Ride {
                    boat: boat.id,
                    rows: place == 0 && !boat.is_cart,
                    ahead: boat.ahead(place),
                    height: 0.0,
                    speed: 0.0,
                    position: boat.body.position,
                    yaw: boat.yaw,
                });
            }
        }
    }

    /// Without moving them.
    pub(super) fn leave_boat(&mut self, index: usize) {
        let player = &mut self.players[index];
        if player.seat.take().is_none() {
            return;
        }
        player.send(ToClient::Ride {
            boat: NO_TARGET,
            rows: false,
            ahead: 0.0,
            height: 0.0,
            speed: 0.0,
            position: player.body.position,
            yaw: 0.0,
        });
        let id = player.id;
        for animal in self.animals.iter_mut().filter(|a| a.rider == Some(id)) {
            animal.rider = None;
        }
        if let Some(boat) = self.boats.iter_mut().find(|b| b.riders.contains(&id)) {
            boat.riders.retain(|rider| *rider != id);
            let boat = boat.id;
            self.seat(boat);
        }
    }

    /// To the shore if there is one, or standing where they were.
    pub(super) fn step_out(&mut self, index: usize) {
        if self.players[index].seat.is_none() {
            return;
        }
        self.leave_boat(index);
        let here = self.players[index].body.position;
        let shore = columns_around(2)
            .into_iter()
            .filter_map(|side| {
                self.floor_near(here + DVec3::new(side.x as f64, 0.5, side.y as f64))
            })
            .find(|floor| (floor.y - here.y).abs() < 1.6);
        self.players[index].teleport(shore.unwrap_or(here + DVec3::Y * 0.6));
    }

    /// Whoever rows moved: the boat and the other one follow.
    pub(super) fn follow_rower(&mut self, index: usize, yaw: Option<f32>) {
        let player = &self.players[index];
        if player.seat.is_none() {
            return;
        }
        self.follow_horseman(index, yaw);
        let player = &self.players[index];
        let (id, position) = (player.id, player.body.position);
        if let Some(boat) = self
            .boats
            .iter_mut()
            .find(|b| !b.is_cart && b.riders.first() == Some(&id))
        {
            boat.yaw = yaw.filter(|yaw| yaw.is_finite()).unwrap_or(boat.yaw);
            boat.body.position = position;
            boat.body.velocity = DVec3::ZERO;
            for (place, rider) in boat.riders.iter().enumerate() {
                if let Some(player) = self.players.iter_mut().find(|p| p.id == *rider) {
                    player.body.position = position;
                    player.seat = Some(boat.seat(place));
                }
            }
        }
    }

    /// Someone hit it. Returns whether it was a boat.
    pub(super) fn break_boat(&mut self, target: u32) -> bool {
        let Some(place) = self.boats.iter().position(|boat| boat.id == target) else {
            return false;
        };
        for index in 0..self.players.len() {
            if self.boats[place].riders.contains(&self.players[index].id) {
                self.step_out(index);
            }
        }
        let boat = self.boats.remove(place);
        // Whoever looks into it stops.
        self.empty(boat.trunk(), Vec::new());
        let place = boat.body.position.floor().as_ivec3();
        for stack in self.chests.remove(&boat.trunk()).unwrap_or_default() {
            if stack.count > 0 {
                let id = self.new_id();
                self.items.push(Item::new(id, stack, place));
            }
        }
        self.drop(boat.item(), 1, boat.body.position);
        self.make_noise(Noise::Break {}, boat.body.position);
        true
    }

    pub(super) fn move_boats(&mut self, seconds: f64) {
        for index in 0..self.players.len() {
            let player = &self.players[index];
            if player.seat.is_none() {
                continue;
            }
            // Dead, asleep, or through a portal.
            let is_near = |place: DVec3| place.distance(player.body.position) < FURTHEST_RIDER;
            let is_there =
                self.boats
                    .iter()
                    .any(|boat| boat.riders.contains(&player.id) && is_near(boat.body.position))
                    || self.animals.iter().any(|horse| {
                        horse.rider == Some(player.id) && is_near(horse.body.position)
                    });
            if !is_there || player.asleep.is_some() || player.gone {
                self.leave_boat(index);
            }
        }
        self.move_carts(seconds);
        self.ride_horses(seconds);
        for boat in self.boats.iter_mut().filter(|boat| !boat.is_cart) {
            let chunk = world::split(boat.body.position.floor().as_ivec3()).0;
            if boat.riders.is_empty() && self.world.chunk(chunk).is_some() {
                boat.body.float(&self.world, DVec3::ZERO, seconds);
            }
        }
        let chests = &mut self.chests;
        self.boats.retain(|boat| {
            let is_there = boat.body.position.y > -20.0;
            if !is_there {
                chests.remove(&boat.trunk());
            }
            is_there
        });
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
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Block, Chunk, Column};

    #[test]
    fn two_friends_cross_the_water_and_the_boat_stays() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_boats_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        // A lake, with a shore at x = 20.
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        for i in 0..20 * 32 {
            let place = IVec3::new(i % 20, 31, i / 20);
            game.world.set_block(place, Block::Water);
        }
        let mut inboxes = Vec::new();
        for client in [1, 2] {
            let (outbox, messages) = Outbox::for_tests();
            inboxes.push(messages);
            game.handle(Event::Connected {
                client,
                outbox,
                is_owner: false,
            });
            let message = ToServer::Join {
                version: protocol::VERSION,
                name: format!("Bob{client}"),
            };
            game.handle(Event::Message { client, message });
        }
        for player in &mut game.players {
            player.body.position = DVec3::new(5.5, 32.0, 5.5);
        }
        game.players[0]
            .pockets
            .give(protocol::Stack::new(Block::Boat, 1));
        let lake = IVec3::new(6, 31, 5);
        game.act(0, ToServer::UseOn { block: lake });
        assert_eq!(game.boats.len(), 1);
        assert_eq!(game.players[0].in_hand(), Block::Air);
        let target = game.boats[0].id;
        for index in [0, 1] {
            game.act(index, ToServer::Use { target });
        }
        assert_eq!(game.boats[0].riders, [1, 2]);

        // The second one can't row, the first one takes both.
        let go = |x: f64| ToServer::Move {
            position: DVec3::new(x, 31.76, 5.5),
            yaw: 0.0,
            pitch: 0.0,
        };
        game.act(1, ToServer::Steer { yaw: 3.0 });
        game.act(1, go(9.0));
        assert_eq!(game.boats[0].body.position.x, 6.5);
        for x in 7..=18 {
            game.act(0, ToServer::Steer { yaw: 1.5 });
            game.act(0, go(x as f64));
            game.move_boats(0.05);
        }
        assert_eq!(game.boats[0].yaw, 1.5);
        assert_eq!(game.players[1].body.position.x, 18.0);

        // Out on the shore, and the other one rows.
        game.act(0, ToServer::Leave {});
        assert_eq!(
            game.players[0].body.position.with_z(0.0),
            DVec3::new(20.5, 32.01, 0.0)
        );
        assert_eq!(game.boats[0].riders, [2]);
        game.act(1, go(15.0));
        assert_eq!(game.boats[0].body.position.x, 15.0);
        // Far away in an instant: not in the boat anymore.
        game.players[1].body.position.x = 1.0;
        game.move_boats(0.05);
        assert!(game.boats[0].riders.is_empty() && game.players[1].seat.is_none());

        game.save();
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        assert_eq!(game.boats.len(), 1);
        assert_eq!(
            (game.boats[0].body.position.x, game.boats[0].yaw),
            (15.0, 1.5)
        );
        assert!(game.break_boat(game.boats[0].id));
        assert_eq!(game.items[0].stack.block, Block::Boat);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
