//! What works once each time power comes: dispensers, droppers and note blocks.

use glam::{DVec3, IVec3};
use protocol::{Noise, Stack};
use world::{Block, Instrument, Realm};

use super::{Game, Item, MAX_ITEMS, SECONDS_OF_FUSE};
use crate::{
    pockets::{DISPENSER_SLOTS, EMPTY, pour, take, wear_down},
    shots::ShotKind,
};

const SHOT_SPEED: f64 = 22.0;
/// Of nobody.
const NO_OWNER: u32 = 0;

/// What a dispenser did with the thing.
enum Done {
    /// It is gone.
    Used,
    Worn,
    Became(Block),
    Nothing,
    /// It only knows how to throw it.
    Unknown,
}

impl Game {
    /// Power just came.
    pub(super) fn ring(&mut self, place: IVec3) {
        match self.world.block(place).note() {
            Some(_) => self.play_note(place),
            None => self.dispense(place),
        }
    }

    /// Nothing is heard with something on it.
    pub(super) fn play_note(&mut self, place: IVec3) {
        let above = self.world.block(place + IVec3::Y);
        if let Some(note) = self.world.block(place).note()
            && above == Block::Air
        {
            let floor = self.world.block(place - IVec3::Y);
            let instrument = Instrument::on(floor) as u8;
            let noise = Noise::Note { note, instrument };
            self.make_noise(noise, place.as_dvec3() + 0.5);
        }
    }

    fn dispense(&mut self, place: IVec3) {
        let block = self.world.block(place);
        let (facing, ahead) = (block.facing(), place + block.facing());
        self.fill_chest(place);
        self.make_noise(Noise::Place {}, place.as_dvec3() + 0.5);
        let luck = self.luck() as usize;
        let stacks = &self.chests[&place][..DISPENSER_SLOTS];
        let filled: Vec<usize> = (0..DISPENSER_SLOTS)
            .filter(|slot| stacks[*slot].count > 0)
            .collect();
        if filled.is_empty() {
            return;
        }
        let slot = filled[luck % filled.len()];
        let one = Stack {
            count: 1,
            ..stacks[slot].clone()
        };
        let is_dropper = block.base() == Block::Dropper;
        if is_dropper && self.is_container(ahead) {
            self.push((place, slot), ahead, facing);
            return;
        }
        let done = match is_dropper {
            true => Done::Unknown,
            false => self.work(&one, ahead, facing),
        };
        let mut left = EMPTY;
        let Some(stacks) = self.chests.get_mut(&place) else {
            return;
        };
        match done {
            Done::Nothing => return,
            Done::Worn => {
                wear_down(&mut stacks[slot], 1, 0);
            }
            Done::Used => {
                take(&mut stacks[slot], 1);
            }
            Done::Became(block) => {
                take(&mut stacks[slot], 1);
                left = Stack::new(block, 1);
                let mut slots = stacks[..DISPENSER_SLOTS].iter_mut();
                slots.any(|slot| pour(&mut left, slot, 1));
            }
            Done::Unknown if self.items.len() >= MAX_ITEMS => return,
            Done::Unknown => left = take(&mut stacks[slot], 1),
        }
        if left.count > 0 {
            let from = place.as_dvec3() + DVec3::new(0.5, 0.3, 0.5) + facing.as_dvec3() * 0.7;
            let id = self.new_id();
            let mut item = Item::thrown(id, left, from, facing.as_dvec3());
            item.body.velocity *= 0.5;
            self.items.push(item);
        }
        self.show_chest(place);
    }

    /// Uses a thing on the block in front.
    fn work(&mut self, thing: &Stack, ahead: IVec3, facing: IVec3) -> Done {
        let block = self.world.block(ahead);
        let below = ahead - IVec3::Y;
        let is_free = block.is_replaceable();
        let shot = match thing.block {
            Block::Arrow => Some(ShotKind::Arrow),
            Block::Egg => Some(ShotKind::Egg),
            Block::Snowball => Some(ShotKind::Snowball),
            potion if potion.is_splash() => Some(ShotKind::Splash(potion, thing.levels[0])),
            _ => None,
        };
        if let Some(kind) = shot {
            let from = ahead.as_dvec3() + 0.5 - facing.as_dvec3() * 0.3;
            let speed = facing.as_dvec3() * SHOT_SPEED + DVec3::Y * 1.5;
            self.shoot(kind, from, speed, NO_OWNER);
            if let Some(shot) = self.shots.last_mut() {
                shot.is_free = true;
            }
            return Done::Used;
        }
        match thing.block {
            Block::WaterBucket | Block::LavaBucket if is_free => {
                let is_hot = Realm::at(ahead.x) == Realm::Nether;
                match thing.block.placed() {
                    // Far too hot.
                    Some(Block::Water) if is_hot => {
                        self.make_noise(Noise::Hiss {}, ahead.as_dvec3() + 0.5);
                    }
                    Some(liquid) => _ = self.set_block(ahead, liquid),
                    None => {}
                }
                Done::Became(Block::Bucket)
            }
            Block::Bucket if let Some(full) = block.in_bucket() => {
                self.set_block(ahead, Block::Air);
                Done::Became(full)
            }
            Block::FlintAndSteel if block == Block::Tnt => {
                self.light(ahead, SECONDS_OF_FUSE);
                Done::Worn
            }
            Block::FlintAndSteel if block == Block::Air => {
                let is_fed = world::fuel_around(&self.world, ahead) > 0;
                if !is_fed && !self.world.block(below).is_opaque() {
                    return Done::Nothing;
                }
                self.set_block(ahead, Block::Fire);
                self.open_portal(ahead);
                Done::Worn
            }
            Block::Tnt if is_free => {
                self.let_fall(Block::Tnt, ahead, Some(SECONDS_OF_FUSE));
                self.make_noise(Noise::Hiss {}, ahead.as_dvec3() + 0.5);
                Done::Used
            }
            Block::BoneMeal => match self.feed_plant(ahead) {
                true => Done::Used,
                false => Done::Nothing,
            },
            Block::Boat | Block::Minecart | Block::ChestMinecart => {
                let yaw = (facing.x as f32).atan2(facing.z as f32);
                let is_put = |game: &mut Self, place| match thing.block {
                    Block::Boat => game.put_boat(place, yaw),
                    cart => game.put_cart(place, yaw, cart == Block::ChestMinecart),
                };
                match is_put(self, ahead) || is_free && is_put(self, below) {
                    true => Done::Used,
                    false => Done::Unknown,
                }
            }
            Block::WaterBucket | Block::LavaBucket | Block::FlintAndSteel | Block::Tnt => {
                Done::Nothing
            }
            _ => Done::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::Save;
    use glam::IVec2;
    use std::sync::Arc;
    use world::{Chunk, Column};

    fn flat(name: &str) -> (Game, std::path::PathBuf) {
        let name = format!("ft_minecraft_{name}_{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&folder);
        let mut game = Game::new(Save::open(&folder, 1).unwrap());
        let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Stone));
        game.world.columns.insert(IVec2::ZERO, column);
        (game, folder)
    }

    /// Power comes, stays, then goes.
    fn pulse(game: &mut Game, place: IVec3) {
        for block in [Block::RedstoneBlock, Block::Air] {
            game.set_block(place, block);
            for _ in 0..6 {
                game.tick_circuits(0.05);
            }
        }
    }

    #[test]
    fn dispensers_use_one_thing_each_time_power_comes() {
        let (mut game, folder) = flat("dispensers");
        let place = IVec3::new(5, 34, 5);
        let (ahead, power) = (place + IVec3::X, place - IVec3::X);
        game.set_block(place, Block::Dispenser.facing_to(IVec3::X));
        game.fill_chest(place);
        let load = |game: &mut Game, block, count| {
            game.chests.get_mut(&place).unwrap()[0] = Stack::new(block, count);
        };
        let held = |game: &Game| {
            let stack = &game.chests[&place][0];
            (stack.block, stack.count)
        };
        load(&mut game, Block::Arrow, 3);
        pulse(&mut game, power);
        assert_eq!(held(&game), (Block::Arrow, 2));
        assert_eq!(game.shots.len(), 1);
        assert!(game.shots[0].velocity.x > 10.0);
        pulse(&mut game, power);
        assert_eq!(held(&game), (Block::Arrow, 1));

        load(&mut game, Block::WaterBucket, 1);
        pulse(&mut game, power);
        assert_eq!(game.world.block(ahead), Block::Water);
        assert_eq!(held(&game), (Block::Bucket, 1));
        pulse(&mut game, power);
        assert_eq!(game.world.block(ahead), Block::Air);
        assert_eq!(held(&game), (Block::WaterBucket, 1));

        load(&mut game, Block::Tnt, 2);
        pulse(&mut game, power);
        assert_eq!((held(&game).1, game.falling.len()), (1, 1));
        load(&mut game, Block::BoneMeal, 2);
        pulse(&mut game, power);
        assert_eq!(held(&game).1, 2, "nothing grows there");
        load(&mut game, Block::Boat, 1);
        game.set_block(ahead - IVec3::Y, Block::Stone);
        pulse(&mut game, power);
        assert_eq!((held(&game).1, game.boats.len()), (0, 1));
        load(&mut game, Block::Dirt, 5);
        pulse(&mut game, power);
        assert_eq!((held(&game).1, game.items.len()), (4, 1));

        // Broken, it gives back the rest.
        game.break_block(place, &Stack::new(Block::IronPickaxe, 1));
        let has = |block| game.items.iter().any(|item| item.stack.block == block);
        assert!(has(Block::Dispenser) && has(Block::Dirt));
        assert!(!game.chests.contains_key(&place));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn droppers_fill_chests_and_never_shoot() {
        let (mut game, folder) = flat("droppers");
        let place = IVec3::new(5, 36, 5);
        let below = place - IVec3::Y;
        game.set_block(place, Block::DropperDown);
        game.fill_chest(place);
        game.chests.get_mut(&place).unwrap()[8] = Stack::new(Block::Arrow, 3);
        pulse(&mut game, place + IVec3::Y);
        assert_eq!((game.items.len(), game.shots.len()), (1, 0));
        game.set_block(below, Block::Chest);
        pulse(&mut game, place + IVec3::Y);
        assert_eq!(game.items.len(), 1);
        assert_eq!(game.chests[&below][0].count, 1);
        // Already powered when the world opens: not again.
        game.set_block(place + IVec3::Y, Block::RedstoneBlock);
        game.circuits = Default::default();
        game.wake_circuits(IVec2::ZERO);
        game.circuits.changed.insert(place);
        game.tick_circuits(0.1);
        assert_eq!(game.chests[&place][8].count, 1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
