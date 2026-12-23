//! Redstone at work: levers, plates, lamps, doors, TNT and pistons.

use std::collections::{HashMap, HashSet};

use glam::{IVec2, IVec3};
use protocol::{Noise, Stack};
use world::{Block, FACINGS};

use super::{Game, SECONDS_OF_FUSE};
use crate::pockets::EMPTY;

/// Torches and repeaters take this long.
const SECONDS_PER_STEP: f64 = 0.1;
/// Before a button or a plate comes back up.
const SECONDS_PRESSED: f64 = 1.0;
/// What an observer sees makes it work for 2 steps.
const SECONDS_SEEN: f64 = SECONDS_PER_STEP * 1.5;

#[derive(Default)]
pub struct Circuits {
    /// Where something changed since the last step.
    pub changed: HashSet<IVec3>,
    /// Buttons and plates, and for how many seconds more.
    pressed: HashMap<IVec3, f64>,
    /// Doors that power holds open: the others can be opened by hand.
    held_doors: HashSet<IVec3>,
    /// What already worked since power came: it does only once.
    rung: HashSet<IVec3>,
    /// Repeaters about to change, and in how many steps.
    waiting: HashMap<IVec3, u32>,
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
        let is_pressed = |block: Block| {
            let is_released = matches!(
                block.base(),
                Block::StoneButton | Block::StonePressurePlate | Block::DetectorRail
            );
            block.is_on() && is_released
        };
        for place in self.save.placed(column, is_pressed) {
            self.circuits.pressed.insert(place, SECONDS_PRESSED);
            self.circuits.changed.insert(place);
        }
        for place in self
            .save
            .placed(column, |b| b == Block::OnObserver.facing_to(b.facing()))
        {
            self.circuits.pressed.insert(place, SECONDS_SEEN);
        }
        // They may have been waiting.
        let is_slow = |block: Block| block.delay() > Some(1);
        let slow = self.save.placed(column, is_slow);
        self.circuits.changed.extend(slow);
        for place in self.save.placed(column, Block::is_rung) {
            if world::is_powered(&self.world, place) {
                self.circuits.rung.insert(place);
            }
        }
        // How strong they were is not saved, and is found again right away.
        for place in self.save.placed(column, |b| b.base() == Block::Comparator) {
            self.world.comparators.insert(place, 0);
            self.circuits.changed.insert(place);
            if self.world.block(place).is_on() {
                let level = self.compare(place).max(1);
                self.world.comparators.insert(place, level);
            }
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
        self.press_rails();
        let released = self.release(since);
        // What is in a chest changes without any block that does.
        for place in self.world.comparators.keys().copied().collect::<Vec<_>>() {
            let held = self.held_behind(place);
            if held.is_some()
                && world::compare(&self.world, place, held) != self.world.comparators[&place]
            {
                self.circuits.changed.insert(place);
            }
        }
        let changed = std::mem::take(&mut self.circuits.changed);
        if changed.is_empty() && self.circuits.waiting.is_empty() {
            return;
        }
        self.observe(&changed, &released);
        let mut near = world::near(&changed);
        let (dust, comparators) = world::settle_dust(&self.world, &near);
        near.extend(world::near(&dust.iter().map(|(place, _)| *place).collect()));
        near.extend(comparators);
        for (place, block) in dust {
            self.set_block(place, block);
        }
        // Everything looks at the same moment, then everything changes.
        let mut reactions = Vec::new();
        let mut machines = Vec::new();
        let mut levels = Vec::new();
        // What a repeater began, it ends, even if the power did not last.
        self.circuits.waiting.retain(|place, left| {
            *left -= 1;
            if *left == 0 {
                let block = self.world.block(*place);
                if block.delay().is_some() && !world::is_locked(&self.world, *place) {
                    reactions.push((*place, block.switched(!block.is_on())));
                }
                near.remove(place);
            }
            *left > 0
        });
        for place in near {
            let block = self.world.block(place);
            if block.base() == Block::Comparator {
                levels.push((place, self.compare(place)));
            } else if let Some(after) = world::react(&self.world, place) {
                match block.delay() {
                    Some(steps @ 2..) => {
                        self.circuits.waiting.entry(place).or_insert(steps - 1);
                    }
                    _ => reactions.push((place, after)),
                }
            } else if block == Block::Tnt
                || block.is_piston()
                || block.is_trapdoor()
                || block.is_rung()
                || block.is_door()
                || block.base() == Block::FenceGate
            {
                machines.push((place, block));
            } else {
                self.circuits.rung.remove(&place);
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
        for (place, level) in levels {
            if self.world.comparators.insert(place, level) != Some(level) {
                self.set_block(place, self.world.block(place).switched(level > 0));
            }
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
            } else if block.is_rung() {
                if !is_powered {
                    self.circuits.rung.remove(&place);
                } else if self.circuits.rung.insert(place) {
                    self.ring(place);
                }
            } else {
                self.power_door(place);
            }
        }
    }

    /// Observers that look at something that changed. Those that were still on
    /// when it did, just released, don't see it.
    fn observe(&mut self, changed: &HashSet<IVec3>, released: &[IVec3]) {
        let is_observer = |block: Block| block.base() == Block::Observer;
        for change in changed {
            let block = self.world.block(*change);
            if is_observer(block) && block.is_on() {
                // Pushed by a piston: nothing would turn it off.
                let left = self.circuits.pressed.entry(*change);
                left.or_insert(SECONDS_SEEN);
            }
            for side in world::AROUND {
                let place = change + side;
                let block = self.world.block(place);
                let is_busy = block.is_on() || released.contains(&place);
                if is_observer(block) && block.facing() == -side && !is_busy {
                    self.circuits.pressed.insert(place, SECONDS_SEEN);
                    self.set_block(place, block.switched(true));
                }
            }
        }
    }

    fn compare(&mut self, place: IVec3) -> u32 {
        let held = self.held_behind(place);
        world::compare(&self.world, place, held)
    }

    /// How full what a comparator looks at is, through a block too.
    fn held_behind(&mut self, place: IVec3) -> Option<u32> {
        let facing = self.world.block(place).facing();
        let behind = place - facing;
        let held = self.fullness(behind);
        if held.is_none() && self.world.block(behind).is_opaque() {
            return self.fullness(behind - facing);
        }
        held
    }

    /// From 0, when it is empty, to 15. None if nothing can be in it.
    fn fullness(&mut self, place: IVec3) -> Option<u32> {
        let block = self.world.block(place);
        // The others don't see what is on them.
        if block.is_rail() && block.base() != Block::DetectorRail {
            return None;
        }
        if block.base() == Block::Cake {
            let slices = std::iter::successors(Some(block), |cake| {
                cake.bitten().filter(|left| *left != Block::Air)
            });
            return Some(slices.count() as u32 * 2);
        }
        if block.base() == Block::Jukebox {
            // Each disc has its own strength.
            return Some(block.played().map_or(0, |disc| (disc as u32 + 1) * 3));
        }
        let part = |stack: &Stack| stack.count as f64 / stack.block.most_in_slot() as f64;
        let mut parts: Vec<f64> = Vec::new();
        if block.is_furnace() {
            let furnace = self.furnaces.entry(place).or_default();
            parts.extend(furnace.slots.iter().map(part));
        } else if block == Block::BrewingStand {
            let stand = self.stands.entry(place).or_default();
            parts.extend(stand.slots.iter().map(part));
        }
        for (place, slots) in self.containers(place) {
            parts.extend(self.chests[&place][..slots].iter().map(part));
        }
        let total: f64 = parts.iter().sum();
        let full = total / parts.len() as f64 * (world::FULL_POWER - 1) as f64;
        match parts.is_empty() {
            true => None,
            false => Some(if total > 0.0 { full as u32 + 1 } else { 0 }),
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

    /// Rails that work while a minecart is on them.
    fn press_rails(&mut self) {
        let carts = self.boats.iter().filter(|boat| boat.is_cart);
        let rails: HashSet<IVec3> = carts
            .filter_map(|cart| world::rail_under(&self.world, cart.body.position))
            .filter(|rail| self.world.block(*rail).base() == Block::DetectorRail)
            .collect();
        for rail in rails {
            self.circuits.pressed.insert(rail, SECONDS_SEEN);
            let block = self.world.block(rail);
            if !block.is_on() {
                self.set_block(rail, block.switched(true));
            }
        }
    }

    fn release(&mut self, seconds: f64) -> Vec<IVec3> {
        let mut released = Vec::new();
        self.circuits.pressed.retain(|place, left| {
            *left -= seconds;
            if *left <= 0.0 {
                released.push(*place);
            }
            *left > 0.0
        });
        for place in &released {
            let place = *place;
            let block = self.world.block(place);
            if matches!(block.base(), Block::Observer | Block::DetectorRail) {
                self.set_block(place, block.switched(false));
            } else if matches!(block.base(), Block::StoneButton | Block::StonePressurePlate) {
                self.set_block(place, block.switched(false));
                self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
            }
        }
        released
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
        let under = gone - IVec3::Y;
        if self.world.block(under) == Block::HangingLantern && !self.world.is_held(under) {
            self.break_block(under, &EMPTY);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::Save;
    use std::sync::Arc;
    use world::{Chunk, Column};

    fn wait(game: &mut Game, steps: u32) {
        for _ in 0..steps * 2 {
            game.tick_circuits(0.05);
        }
    }

    #[test]
    fn comparators_read_chests_and_observers_see_changes() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_comparators_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column.clone());
        let at = |x, z| IVec3::new(x, 32, z);

        // A chest, a block, a comparator and a line of dust.
        game.set_block(at(2, 5), Block::Chest);
        game.fill_chest(at(2, 5));
        game.set_block(at(3, 5), Block::Stone);
        game.set_block(at(4, 5), Block::Comparator.facing_to(IVec3::X));
        for x in 5..22 {
            game.set_block(at(x, 5), Block::Redstone);
        }
        let lit = |game: &Game| {
            let is_lit = |x: &i32| game.world.block(at(*x, 5)).is_on();
            (5..22).filter(is_lit).count()
        };
        wait(&mut game, 3);
        assert_eq!(lit(&game), 0);
        let fill = |game: &mut Game, slots: usize| {
            let chest = game.chests.get_mut(&at(2, 5)).unwrap();
            chest[..slots].fill(Stack::new(Block::Stone, 64));
        };
        game.chests.get_mut(&at(2, 5)).unwrap()[8] = Stack::new(Block::Stone, 1);
        wait(&mut game, 3);
        assert_eq!(lit(&game), 1);
        fill(&mut game, 14);
        wait(&mut game, 3);
        assert_eq!(lit(&game), 8);

        // The same after the world was closed.
        game.save();
        drop(game);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        game.save.apply(IVec2::ZERO, &mut column);
        game.world.columns.insert(IVec2::ZERO, column);
        game.wake_circuits(IVec2::ZERO);
        assert_eq!(game.world.comparators[&at(4, 5)], 8);
        wait(&mut game, 1);
        assert_eq!(lit(&game), 8);
        fill(&mut game, 27);
        wait(&mut game, 3);
        assert_eq!(lit(&game), 15);
        game.set_block(at(3, 5), Block::Cake);
        wait(&mut game, 3);
        assert_eq!(lit(&game), 14);

        // It sees a block come, and works for a moment.
        let observer = Block::Observer.facing_to(IVec3::X);
        game.set_block(at(10, 20), observer);
        game.set_block(at(9, 20), Block::RedstoneLamp);
        wait(&mut game, 4);
        assert!(!game.world.block(at(9, 20)).is_on());
        game.set_block(at(11, 20), Block::Stone);
        wait(&mut game, 2);
        assert!(game.world.block(at(9, 20)).is_on());
        wait(&mut game, 4);
        assert!(!game.world.block(at(9, 20)).is_on());
        assert_eq!(game.world.block(at(10, 20)), observer);
        // Two that look at each other never stop.
        game.set_block(at(11, 20), observer.facing_to(IVec3::NEG_X));
        game.set_block(at(11, 21), Block::Stone);
        let mut changes = 0;
        for _ in 0..20 {
            let before = game.world.block(at(10, 20));
            wait(&mut game, 1);
            changes += (game.world.block(at(10, 20)) != before) as u32;
        }
        assert!(changes >= 6, "{changes}");
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn repeaters_powered_from_the_side_keep_their_state() {
        let folder = std::env::temp_dir().join(format!("ft_minecraft_lock_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let at = |x, z| IVec3::new(x, 32, z);
        let (repeater, input, side) = (at(5, 5), at(4, 5), at(5, 7));
        let first = Block::RedstoneRepeater.facing_to(IVec3::X);
        // With and without waiting.
        for block in [first, first.next_delay().next_delay()] {
            game.set_block(repeater, block);
            game.set_block(at(5, 6), Block::RedstoneRepeater.facing_to(IVec3::NEG_Z));
            for was_on in [false, true] {
                let lever = |is_on| Block::Lever.switched(is_on);
                let mut set = |place, is_on| {
                    game.set_block(place, lever(is_on));
                    wait(&mut game, 8);
                    let is_locked = world::is_locked(&game.world, repeater);
                    (game.world.block(repeater).is_on(), is_locked)
                };
                assert_eq!(set(side, false), (false, false));
                assert_eq!(set(input, was_on), (was_on, false));
                assert_eq!(set(side, true), (was_on, true));
                assert_eq!(set(input, !was_on), (was_on, true));
                assert_eq!(set(side, false), (!was_on, false));
                assert_eq!(set(input, false), (false, false));
            }
        }
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn slow_repeaters_wait_and_keep_short_pulses() {
        let folder =
            std::env::temp_dir().join(format!("ft_minecraft_repeaters_{}", std::process::id()));
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        let at = |x| IVec3::new(x, 32, 5);
        let mut repeater = Block::RedstoneRepeater.facing_to(IVec3::X);
        for delay in 1..=4 {
            assert_eq!(repeater.delay(), Some(delay));
            assert_eq!(repeater.facing(), IVec3::X);
            game.set_block(at(4), Block::Lever);
            game.set_block(at(5), repeater);
            wait(&mut game, 6);
            // On for one step only.
            game.set_block(at(4), Block::OnLever);
            let mut seen = Vec::new();
            for step in 0..10 {
                wait(&mut game, 1);
                if step == 0 {
                    game.set_block(at(4), Block::Lever);
                }
                seen.push(game.world.block(at(5)).is_on());
            }
            let first = seen.iter().position(|is_on| *is_on);
            assert_eq!(first, Some(delay as usize - 1), "{seen:?}");
            let lasted = seen.iter().filter(|is_on| **is_on).count();
            assert_eq!(lasted, delay as usize, "{seen:?}");
            repeater = repeater.next_delay();
        }
        assert_eq!(repeater, Block::RedstoneRepeater.facing_to(IVec3::X));
        drop(game);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
