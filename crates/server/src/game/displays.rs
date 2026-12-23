//! Item frames on walls, and armor stands: they show what we put in them.

use glam::{DVec3, IVec3};
use protocol::{Armor, Entity, EntityKind, Noise, REACH, Stack, Wire};
use world::{Block, Body, Motion, Realm, World};

use super::Game;
use crate::{dragon::still, pockets::EMPTY};

/// From the middle of its place to a frame.
const TO_WALL: f64 = 0.44;
/// How many ways the thing in a frame can be turned.
const TURNS: u8 = 8;

pub struct Display {
    pub id: u32,
    is_stand: bool,
    body: Body,
    yaw: f32,
    /// Of an armor stand: from the helmet to the boots, then what it holds.
    /// Only the last one is used in frames.
    things: [Stack; 5],
    turn: u8,
}

/// Where `block` goes on an armor stand.
fn slot_of(block: Block) -> usize {
    match block.armor() {
        Some((_, slot)) => slot,
        None if block == Block::Elytra => 1,
        None => 4,
    }
}

impl Display {
    fn new(id: u32, is_stand: bool, position: DVec3, yaw: f32) -> Self {
        let (half_width, height) = if is_stand { (0.25, 1.9) } else { (0.375, 0.75) };
        Self {
            id,
            is_stand,
            body: Body::new(position, half_width, height),
            yaw,
            things: [EMPTY; 5],
            turn: 0,
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        self.is_stand.write(out);
        self.body.position.write(out);
        self.yaw.write(out);
        self.turn.write(out);
        self.things.to_vec().write(out);
    }

    pub fn read(id: u32, input: &mut &[u8]) -> Option<Self> {
        let is_stand = Wire::read(input)?;
        let (position, yaw) = (Wire::read(input)?, Wire::read(input)?);
        let mut display = Self::new(id, is_stand, position, yaw);
        display.turn = Wire::read(input)?;
        display.things = Vec::<Stack>::read(input)?.try_into().ok()?;
        Some(display)
    }

    pub fn position(&self) -> DVec3 {
        self.body.position
    }

    fn item(&self) -> Block {
        match self.is_stand {
            true => Block::ArmorStand,
            false => Block::ItemFrame,
        }
    }

    pub fn entity(&self) -> Entity {
        let [helmet, chestplate, leggings, boots, held] = self.things.each_ref().map(|s| s.block);
        let kind = match self.is_stand {
            true => EntityKind::ArmorStand {
                held,
                armor: Armor {
                    helmet,
                    chestplate,
                    leggings,
                    boots,
                },
            },
            false => EntityKind::Frame {
                held,
                turn: self.turn,
            },
        };
        let mut entity = still(self.id, kind, self.body.position);
        entity.yaw = self.yaw;
        entity
    }

    /// Returns whether it is still in its place.
    fn tick(&mut self, world: &World, seconds: f64) -> bool {
        let place = self.body.position.floor().as_ivec3();
        if world.chunk(world::split(place).0).is_none() {
            return true;
        }
        if self.is_stand {
            self.body.step(world, Motion::default(), seconds);
            return self.body.position.y > Realm::VOID;
        }
        let out = DVec3::new(self.yaw.sin() as f64, 0.0, -self.yaw.cos() as f64);
        let wall = place - out.round().as_ivec3();
        world.chunk(world::split(wall).0).is_none()
            || world.block(wall).is_opaque() && !world.block(place).is_opaque()
    }
}

impl Game {
    /// A frame or a stand from someone's hand. Returns whether there was room for it.
    pub(super) fn put_display(&mut self, index: usize, place: IVec3, against: IVec3) -> bool {
        let player = &self.players[index];
        let is_stand = player.in_hand() == Block::ArmorStand;
        let out = place.wrapping_sub(against);
        let block = self.world.block(place);
        if !player.can_reach(place) || !block.is_passable() || block.is_liquid() {
            return false;
        }
        let middle = place.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        let (position, yaw) = if is_stand {
            // It looks back at who put it, or at a corner.
            let eighth = std::f32::consts::FRAC_PI_4;
            let yaw = (player.yaw / eighth).round() * eighth + std::f32::consts::PI;
            (middle, yaw)
        } else {
            if !world::FACINGS.contains(&out) || !self.world.block(against).is_opaque() {
                return false;
            }
            let yaw = (out.x as f32).atan2(-out.z as f32);
            (middle - out.as_dvec3() * TO_WALL + DVec3::Y * 0.125, yaw)
        };
        let is_taken = |other: &Display| {
            other.is_stand == is_stand && other.body.position.distance(position) < 0.4
        };
        if self.displays.iter().any(is_taken) {
            return false;
        }
        let id = self.new_id();
        self.displays
            .push(Display::new(id, is_stand, position, yaw));
        self.players[index].take_from_hand();
        self.make_noise(Noise::Place {}, position);
        true
    }

    /// Puts what is in hand there, or takes it back. Returns whether it is one of them.
    pub(super) fn use_display(&mut self, index: usize, target: u32) -> bool {
        let Some(display) = self.displays.iter_mut().find(|d| d.id == target) else {
            return false;
        };
        let player = &mut self.players[index];
        let position = display.body.position;
        if player.eyes().distance(position) > REACH + 1.5 {
            return true;
        }
        let held = player.in_hand();
        let slot = if display.is_stand { slot_of(held) } else { 4 };
        let is_full = |stack: &Stack| stack.block != Block::Air;
        if !display.is_stand && is_full(&display.things[slot]) {
            display.turn = (display.turn + 1) % TURNS;
        } else if held == Block::Air {
            let Some(thing) = display.things.iter_mut().find(|thing| is_full(thing)) else {
                return true;
            };
            let left = player.pockets.give(std::mem::replace(thing, EMPTY));
            player.send_inventory();
            self.throw(index, left);
        } else if !is_full(&display.things[slot]) {
            display.things[slot] = Stack {
                count: 1,
                ..player.held().clone()
            };
            player.take_from_hand();
        } else {
            return true;
        }
        self.make_noise(Noise::Place {}, position);
        true
    }

    /// Someone hit it. A frame loses what is in it first.
    pub(super) fn hit_display(&mut self, target: u32) -> bool {
        let Some(place) = self.displays.iter().position(|d| d.id == target) else {
            return false;
        };
        let display = &mut self.displays[place];
        let position = display.body.position;
        let thing = &mut display.things[4];
        if !display.is_stand && thing.block != Block::Air {
            let thing = std::mem::replace(thing, EMPTY);
            self.drop_item(thing, position.floor().as_ivec3());
            self.make_noise(Noise::Place {}, position);
        } else {
            self.break_display(place);
        }
        true
    }

    fn break_display(&mut self, place: usize) {
        let display = self.displays.remove(place);
        let position = display.body.position;
        for thing in display.things.iter().filter(|thing| thing.count > 0) {
            self.drop_item(thing.clone(), position.floor().as_ivec3());
        }
        self.drop(display.item(), 1, position);
        self.make_noise(Noise::Break {}, position);
    }

    pub(super) fn move_displays(&mut self, seconds: f64) {
        for place in (0..self.displays.len()).rev() {
            if !self.displays[place].tick(&self.world, seconds) {
                self.break_display(place);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::IVec2;
    use protocol::ToServer;
    use std::sync::Arc;
    use world::{Chunk, Column};

    use super::*;
    use crate::{
        network::{Event, Outbox},
        save::Save,
    };

    #[test]
    fn frames_and_stands_keep_what_they_are_given() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_displays_{}", std::process::id()));
        _ = std::fs::remove_dir_all(&folder);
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
        game.players[0].body.position = DVec3::new(8.5, 32.0, 8.5);
        let hold = |game: &mut Game, block| {
            game.players[0].replace_held(Stack::new(block, (block != Block::Air) as u32));
        };
        let put = |game: &mut Game, block, against| {
            let slot = game.players[0].selected();
            game.act(
                0,
                ToServer::Place {
                    block,
                    slot,
                    against,
                    is_high: false,
                },
            );
        };

        let (wall, front) = (IVec3::new(8, 33, 6), IVec3::new(8, 33, 7));
        game.world.set_block(wall, Block::Stone);
        hold(&mut game, Block::ItemFrame);
        put(&mut game, front, front - IVec3::Y);
        assert!(game.displays.is_empty(), "only on walls");
        put(&mut game, front, wall);
        assert_eq!(game.players[0].in_hand(), Block::Air);
        let frame = game.displays[0].id;
        hold(&mut game, Block::Diamond);
        for _ in 0..3 {
            game.act(0, ToServer::Use { target: frame });
        }
        let is_shown = |game: &Game, turned| {
            matches!(
                game.displays[0].entity().kind,
                EntityKind::Frame { held: Block::Diamond, turn } if turn == turned
            )
        };
        assert!(is_shown(&game, 2));

        let floor = IVec3::new(10, 31, 8);
        hold(&mut game, Block::ArmorStand);
        put(&mut game, floor + IVec3::Y, floor);
        let stand = game.displays[1].id;
        for piece in [Block::IronHelmet, Block::Elytra, Block::Torch] {
            hold(&mut game, piece);
            game.act(0, ToServer::Use { target: stand });
            assert_eq!(game.players[0].in_hand(), Block::Air);
        }
        game.act(0, ToServer::Use { target: stand });
        assert_eq!(game.players[0].in_hand(), Block::IronHelmet);

        // Kept in the save.
        game.save.save_displays(&game.displays).unwrap();
        let saved = game.save.load_displays(100);
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[1].things, game.displays[1].things);
        assert_eq!(saved[1].things[1].block, Block::Elytra);
        assert!(saved[0].turn == 2 && !saved[0].is_stand && saved[1].id == 101);

        game.move_displays(0.05);
        assert_eq!(game.displays.len(), 2);
        // The first hit only takes what is in it.
        let swing = |game: &mut Game, target| {
            game.players[0].body.position = DVec3::new(8.5, 32.0, 8.5);
            game.hit_display(target)
        };
        assert!(swing(&mut game, frame));
        assert_eq!(game.items.last().unwrap().stack.block, Block::Diamond);
        game.world.set_block(wall, Block::Air);
        game.move_displays(0.05);
        assert_eq!(game.items.last().unwrap().stack.block, Block::ItemFrame);
        assert!(swing(&mut game, stand) && game.displays.is_empty());
        assert_eq!(game.items.len(), 5, "with the wings and the torch");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
