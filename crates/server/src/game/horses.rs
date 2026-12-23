//! Horses: they throw their first riders, then keep them. With a saddle, they go
//! where their rider wants.

use glam::DVec3;
use protocol::{Noise, ToClient};
use world::Block;

use super::Game;
use crate::animals::Animal;

/// Before a wild one makes up its mind.
const SECONDS_OF_DOUBT: f64 = 3.0;
/// Of their riders, from the ground, and how far ahead of the middle.
const HEIGHT: f32 = 1.1;
const AHEAD: f32 = -0.1;

fn saddle(yaw: f32) -> DVec3 {
    protocol::seat(yaw, AHEAD) + DVec3::Y * HEIGHT as f64
}

impl Game {
    /// The right button on a horse.
    pub(super) fn touch_horse(&mut self, index: usize, place: usize) {
        let player = &mut self.players[index];
        let horse = &mut self.animals[place];
        let held = player.in_hand();
        let position = horse.body.position;
        if held == Block::Saddle && horse.is_tame() && !horse.is_saddled && !horse.is_young() {
            horse.is_saddled = true;
            player.take_from_hand();
            self.mount(index, place);
            self.make_noise(Noise::Place {}, position);
        } else if held.horse_armor().is_some()
            && horse.is_tame()
            && !horse.is_young()
            && horse.barding == Block::Air
        {
            horse.barding = held;
            player.take_from_hand();
            self.make_noise(Noise::Place {}, position);
        } else if held == Block::Shears && horse.barding != Block::Air && horse.rider.is_none() {
            // First, like in the order it was put on.
            let armor = std::mem::replace(&mut horse.barding, Block::Air);
            self.drop(armor, 1, position);
            self.use_tool(index, 1);
            self.make_noise(Noise::Break {}, position);
        } else if held == Block::Shears && horse.is_saddled && horse.rider.is_none() {
            horse.is_saddled = false;
            self.drop(Block::Saddle, 1, position);
            self.use_tool(index, 1);
            self.make_noise(Noise::Break {}, position);
        } else if horse.feed(held) {
            player.take_from_hand();
            self.make_noise(Noise::Eat {}, position);
        } else {
            self.mount(index, place);
        }
    }

    fn mount(&mut self, index: usize, place: usize) {
        let player = &mut self.players[index];
        let horse = &mut self.animals[place];
        if horse.is_young() || horse.rider.is_some() || player.seat.is_some() {
            return;
        }
        horse.rider = Some(player.id);
        horse.doubt = SECONDS_OF_DOUBT;
        player.body.position = horse.body.position;
        player.gliding = false;
        self.sit_on_horse(index, place);
    }

    /// Tells the rider what they can do.
    fn sit_on_horse(&mut self, index: usize, place: usize) {
        let horse = &self.animals[place];
        let player = &mut self.players[index];
        player.seat = Some(saddle(horse.yaw));
        player.send(ToClient::Ride {
            boat: horse.id,
            rows: horse.is_steered(),
            ahead: AHEAD,
            height: HEIGHT,
            speed: horse.gallop(),
            position: horse.body.position,
            yaw: horse.yaw,
        });
    }

    pub(super) fn is_steering_horse(&self, player: u32) -> bool {
        let is_theirs = |animal: &Animal| animal.rider == Some(player) && animal.is_steered();
        self.animals.iter().any(is_theirs)
    }

    /// Their rider moved.
    pub(super) fn follow_horseman(&mut self, index: usize, yaw: Option<f32>) {
        let player = &mut self.players[index];
        let id = player.id;
        let horse = self.animals.iter_mut().find(|a| a.rider == Some(id));
        if let Some(horse) = horse.filter(|horse| horse.is_steered()) {
            horse.yaw = yaw.filter(|yaw| yaw.is_finite()).unwrap_or(horse.yaw);
            horse.body.position = player.body.position;
            horse.body.velocity = DVec3::ZERO;
            player.seat = Some(saddle(horse.yaw));
        }
    }

    /// Those who are not steered take their rider along, or throw them.
    pub(super) fn ride_horses(&mut self, seconds: f64) {
        for place in 0..self.animals.len() {
            let horse = &mut self.animals[place];
            let Some(rider) = horse.rider else {
                continue;
            };
            let Some(index) = self.players.iter().position(|p| p.id == rider) else {
                horse.rider = None;
                continue;
            };
            if horse.is_steered() {
                continue;
            }
            let player = &mut self.players[index];
            player.body.position = horse.body.position;
            player.seat = Some(saddle(horse.yaw));
            if horse.is_tame() {
                continue;
            }
            horse.doubt -= seconds;
            if horse.doubt > 0.0 {
                continue;
            }
            horse.doubt = SECONDS_OF_DOUBT;
            let position = horse.body.position;
            let luck = self.luck();
            let horse = &mut self.animals[place];
            // It gets used to people.
            horse.temper = horse.temper.saturating_add(1);
            if luck % 8 < horse.temper as u32 {
                let player = &mut self.players[index];
                horse.owner = player.name.clone();
                let text = "It trusts you now: with a saddle, you choose where to go".into();
                player.send(ToClient::Message { text });
                self.make_noise(Noise::Eat {}, position);
            } else {
                self.step_out(index);
                self.make_noise(Noise::Snort {}, position);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        animals::AnimalKind,
        network::{Event, Outbox},
        save::Save,
    };
    use glam::{IVec2, IVec3};
    use protocol::{Stack, ToServer};
    use std::sync::Arc;
    use world::{Chunk, Column};

    #[test]
    fn a_horse_is_won_over_then_goes_where_we_want() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_horse_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        for side in world::columns_around(3) {
            game.world.columns.insert(side, column.clone());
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
        let field = DVec3::new(5.5, 32.0, 5.5);
        let horse = Animal::new(50, AnimalKind::Horse, field);
        game.animals.push(horse.with_luck(24));
        let mut falls = 0;
        while !game.animals[0].is_tame() {
            game.players[0].body.position = game.animals[0].body.position + DVec3::X;
            game.act(0, ToServer::Use { target: 50 });
            assert_eq!(game.animals[0].rider, Some(1));
            assert!(!game.is_steering_horse(1));
            for _ in 0..61 {
                game.move_animals(0.05);
                game.move_boats(0.05);
            }
            falls += game.players[0].seat.is_none() as u32;
            assert!(falls < 8, "it gets used to people");
        }
        assert_eq!(game.animals[0].owner, "Bob");
        assert!(game.players[0].seat.is_some(), "it threw a friend");
        game.act(0, ToServer::Leave {});
        assert_eq!(game.animals[0].rider, None);

        game.players[0].pockets.give(Stack::new(Block::Saddle, 1));
        game.players[0].body.position = game.animals[0].body.position + DVec3::X;
        game.act(0, ToServer::Use { target: 50 });
        assert!(game.is_steering_horse(1));
        assert_eq!(game.players[0].in_hand(), Block::Air);
        let start = game.players[0].body.position;
        let position = start + DVec3::X * 0.4;
        let (yaw, pitch) = (1.0, 0.0);
        game.act(0, ToServer::Steer { yaw });
        let message = ToServer::Move {
            position,
            yaw,
            pitch,
        };
        game.act(0, message);
        game.move_animals(0.05);
        game.move_boats(0.05);
        assert_eq!(game.animals[0].body.position, position);
        assert_eq!(game.animals[0].yaw, 1.0);
        assert!(game.players[0].seat.is_some());

        // Its armor, on and off.
        game.act(0, ToServer::Leave {});
        game.players[0]
            .pockets
            .give(Stack::new(Block::DiamondHorseArmor, 1));
        game.players[0].body.position = game.animals[0].body.position + DVec3::X;
        game.act(0, ToServer::Use { target: 50 });
        assert_eq!(game.animals[0].barding, Block::DiamondHorseArmor);
        assert_eq!(game.players[0].in_hand(), Block::Air);
        let mut hit = |armor| {
            let horse = &mut game.animals[0];
            (horse.health, horse.barding) = (20, armor);
            horse.hurt(10, DVec3::ZERO);
            20 - horse.health
        };
        assert_eq!((hit(Block::Air), hit(Block::DiamondHorseArmor)), (10, 6));

        let mut bytes = Vec::new();
        game.animals[0].write(&mut bytes);
        let saved = Animal::read(51, &mut &bytes[..]).unwrap();
        assert!(saved.is_saddled && saved.is_tame() && saved.rider.is_none());
        assert_eq!(saved.barding, Block::DiamondHorseArmor);
        assert_eq!(saved.gallop(), game.animals[0].gallop());
        game.players[0].pockets.give(Stack::new(Block::Shears, 1));
        game.act(0, ToServer::Use { target: 50 });
        assert_eq!(game.animals[0].barding, Block::Air);
        assert!(game.animals[0].is_saddled);

        // Without it, they fall on their feet.
        game.animals.clear();
        game.move_boats(0.05);
        assert!(game.players[0].seat.is_none());
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn hay_heals_horses_and_softens_falls() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_hay_{}", std::process::id()));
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
        // Still a bit above the ground, for the server.
        game.players[0].body.position = DVec3::new(5.5, 33.8, 5.5);
        let ground = IVec3::new(5, 31, 5);
        for (block, damage) in [(Block::Stone, 10), (Block::HayBale, 2)] {
            game.world.set_block(ground, block);
            game.players[0].health = protocol::MAX_HEALTH;
            game.act(0, ToServer::Land { blocks: 13.0 });
            assert_eq!(protocol::MAX_HEALTH - game.players[0].health, damage);
        }

        let mut horse = Animal::new(50, AnimalKind::Horse, DVec3::ZERO);
        assert!(!horse.feed(Block::HayBale), "it is fine");
        horse.health = 1;
        assert!(horse.feed(Block::HayBale));
        assert_eq!(
            horse.health,
            Animal::new(51, AnimalKind::Horse, DVec3::ZERO)
                .health
                .min(21)
        );
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
