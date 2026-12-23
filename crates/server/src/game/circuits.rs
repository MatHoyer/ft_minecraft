//! Redstone at work: levers, plates, lamps, doors, TNT and pistons.

use std::collections::{HashMap, HashSet};

use glam::{IVec2, IVec3};
use protocol::Noise;
use world::{Block, FACINGS};

use super::{Game, SECONDS_OF_FUSE};
use crate::pockets::EMPTY;

/// Torches and repeaters take this long.
const SECONDS_PER_STEP: f64 = 0.1;
/// Before a button or a plate comes back up.
const SECONDS_PRESSED: f64 = 1.0;

#[derive(Default)]
pub struct Circuits {
    /// Where something changed since the last step.
    pub changed: HashSet<IVec3>,
    /// Buttons and plates, and for how many seconds more.
    pressed: HashMap<IVec3, f64>,
    /// Doors that power holds open: the others can be opened by hand.
    held_doors: HashSet<IVec3>,
    since_step: f64,
}

impl Game {
    /// Levers and buttons.
    pub(super) fn switch(&mut self, place: IVec3) {
        let block = self.world.block(place);
        if block.base() == Block::StoneButton {
            self.circuits.pressed.insert(place, SECONDS_PRESSED);
        }
        let is_on = block.base() == Block::StoneButton || !block.is_on();
        self.set_block(place, block.switched(is_on));
        self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
    }

    /// What was pressed when a column was left comes back up.
    pub(super) fn wake_circuits(&mut self, column: IVec2) {
        for place in self.save.pressed(column) {
            self.circuits.pressed.insert(place, SECONDS_PRESSED);
            self.circuits.changed.insert(place);
        }
    }

    pub(super) fn tick_circuits(&mut self, seconds: f64) {
        self.circuits.since_step += seconds;
        // A bit less: 2 ticks must be enough whatever the rounding.
        if self.circuits.since_step < SECONDS_PER_STEP * 0.99 {
            return;
        }
        let since = std::mem::take(&mut self.circuits.since_step);
        self.press_plates();
        self.release(since);
        let changed = std::mem::take(&mut self.circuits.changed);
        if changed.is_empty() {
            return;
        }
        let mut near = world::near(&changed);
        let dust = world::settle_dust(&self.world, &near);
        near.extend(world::near(&dust.iter().map(|(place, _)| *place).collect()));
        for (place, block) in dust {
            self.set_block(place, block);
        }
        // Everything looks at the same moment, then everything changes.
        let mut reactions = Vec::new();
        let mut machines = Vec::new();
        for place in near {
            let block = self.world.block(place);
            if let Some(after) = world::react(&self.world, place) {
                reactions.push((place, after));
            } else if block == Block::Tnt
                || block.is_piston()
                || matches!(block.base(), Block::Door | Block::FenceGate)
            {
                machines.push((place, block));
            }
        }
        // Always in the same order, or two pistons would not always do the same.
        machines.sort_by_key(|(place, _)| place.to_array());
        let machines: Vec<_> = machines
            .into_iter()
            .map(|(place, block)| (place, block, world::is_powered(&self.world, place)))
            .collect();
        for (place, after) in reactions {
            self.set_block(place, after);
        }
        for (place, block, is_powered) in machines {
            // An earlier one may have moved it.
            if self.world.block(place) != block {
                continue;
            }
            if block == Block::Tnt {
                if is_powered {
                    self.light(place, SECONDS_OF_FUSE);
                }
            } else if block.is_piston() {
                match (is_powered, world::is_extended(&self.world, place)) {
                    (true, false) => self.extend(place),
                    (false, true) => self.retract(place),
                    _ => {}
                }
            } else {
                self.power_door(place);
            }
        }
    }

    fn press_plates(&mut self) {
        let feet = |body: &world::Body| body.position.floor().as_ivec3();
        let players = self.players.iter().map(|p| feet(&p.body));
        let monsters = self.monsters.iter().map(|m| feet(&m.body));
        let animals = self.animals.iter().map(|a| feet(&a.body));
        let pressed: HashSet<IVec3> = players
            .chain(monsters)
            .chain(animals)
            .filter(|place| self.world.block(*place).base() == Block::StonePressurePlate)
            .collect();
        for place in pressed {
            self.circuits.pressed.insert(place, SECONDS_PRESSED);
            if !self.world.block(place).is_on() {
                self.set_block(place, Block::OnStonePressurePlate);
                self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
            }
        }
    }

    fn release(&mut self, seconds: f64) {
        let mut released = Vec::new();
        self.circuits.pressed.retain(|place, left| {
            *left -= seconds;
            if *left <= 0.0 {
                released.push(*place);
            }
            *left > 0.0
        });
        for place in released {
            let block = self.world.block(place);
            if matches!(block.base(), Block::StoneButton | Block::StonePressurePlate) {
                self.set_block(place, block.switched(false));
                self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
            }
        }
    }

    /// Opens when power comes, closes when it goes.
    fn power_door(&mut self, half: IVec3) {
        let door = self.world.block(half);
        let other = half + door.other_half().unwrap_or_default();
        let bottom = if other.y < half.y { other } else { half };
        let is_powered =
            world::is_powered(&self.world, half) || world::is_powered(&self.world, other);
        if is_powered == self.circuits.held_doors.contains(&bottom) {
            return;
        }
        if door.is_open_door() != is_powered {
            self.toggle_door(bottom);
            if self.world.block(half) == door {
                // Someone stands in it: try again.
                self.circuits.changed.insert(bottom);
                return;
            }
        }
        if is_powered {
            self.circuits.held_doors.insert(bottom);
        } else {
            self.circuits.held_doors.remove(&bottom);
        }
    }

    fn extend(&mut self, piston: IVec3) {
        let Some(line) = world::pushed(&self.world, piston) else {
            return;
        };
        let facing = self.world.block(piston).facing();
        let end = piston + facing * (line.len() as i32 + 1);
        if self.world.block(end).is_fragile() {
            self.break_block(end, &EMPTY);
        }
        for place in line.iter().rev() {
            let block = self.world.block(*place);
            self.set_block(place + facing, block);
        }
        self.set_block(piston + facing, Block::PistonHead.facing_to(facing));
        // What was on the blocks that left.
        for place in &line {
            self.drop_floating(*place);
        }
        let filled: Vec<IVec3> = line
            .iter()
            .map(|place| place + facing)
            .chain([piston + facing])
            .collect();
        self.push_bodies(&filled, facing);
        self.make_noise(Noise::Place {}, piston.as_dvec3() + 0.5);
    }

    fn retract(&mut self, piston: IVec3) {
        let block = self.world.block(piston);
        let head = piston + block.facing();
        self.set_block(head, Block::Air);
        let far = head + block.facing();
        if block.base() == Block::StickyPiston && world::is_pulled(&self.world, far) {
            let pulled = self.world.block(far);
            self.set_block(far, Block::Air);
            self.set_block(head, pulled);
            self.drop_floating(far);
        }
        self.drop_floating(head);
        self.make_noise(Noise::Place {}, piston.as_dvec3() + 0.5);
    }

    /// What stood or hung on a block that isn't there anymore.
    pub(super) fn drop_floating(&mut self, gone: IVec3) {
        for side in FACINGS.into_iter().chain([IVec3::Y]) {
            let block = self.world.block(gone + side);
            let hung = block.wall() == Some(-side) || block.is_chorus();
            if (hung || side == IVec3::Y) && !self.world.is_held(gone + side) {
                self.break_block(gone + side, &EMPTY);
            }
        }
    }

    /// Those who are where blocks just arrived.
    fn push_bodies(&mut self, filled: &[IVec3], facing: IVec3) {
        let push = facing.as_dvec3();
        let is_hit = |body: &world::Body| {
            filled
                .iter()
                .any(|place| body.touches(body.position, *place))
        };
        for player in &mut self.players {
            if is_hit(&player.body) {
                player.teleport(player.body.position + push);
            }
        }
        let monsters = self.monsters.iter_mut().map(|m| &mut m.body);
        let animals = self.animals.iter_mut().map(|a| &mut a.body);
        let items = self.items.iter_mut().map(|i| &mut i.body);
        for body in monsters.chain(animals).chain(items) {
            if is_hit(body) {
                body.position += push;
            }
        }
    }
}
