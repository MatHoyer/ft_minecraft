//! Fire that spreads to what burns around it.

use std::collections::HashMap;

use glam::IVec3;
use world::Block;

use super::{Game, SECONDS_OF_FUSE};

const SECONDS_PER_STEP: f64 = 1.5;
/// With more, new fires don't spread: a forest must not slow everyone down.
const MOST_FIRES: usize = 400;

/// Fires lit since the world was loaded, and the seconds before their next step.
/// The others only burn out, see `nature.rs`.
#[derive(Default)]
pub struct Fires(HashMap<IVec3, f64>);

impl Fires {
    /// Whatever is there now.
    pub fn changed(&mut self, place: IVec3, block: Block) {
        if block == Block::Fire {
            self.0.insert(place, SECONDS_PER_STEP);
        } else {
            self.0.remove(&place);
        }
    }
}

impl Game {
    pub(super) fn tick_fires(&mut self, seconds: f64) {
        let mut ready = Vec::new();
        for (place, left) in &mut self.fires.0 {
            *left -= seconds;
            if *left <= 0.0 {
                *left += SECONDS_PER_STEP;
                ready.push(*place);
            }
        }
        for fire in ready {
            // An earlier one may have changed it.
            if self.world.block(fire) == Block::Fire {
                self.burn(fire);
            } else {
                self.fires.0.remove(&fire);
            }
        }
    }

    fn burn(&mut self, fire: IVec3) {
        let is_eternal = self.world.block(fire - IVec3::Y) == Block::Netherrack;
        let feeds = world::fuel_around(&self.world, fire);
        let lasts = if feeds > 0 && !self.is_rained_on(fire) {
            10
        } else {
            2
        };
        if !is_eternal && self.luck().is_multiple_of(lasts) {
            self.set_block(fire, Block::Air);
        }
        for side in world::AROUND {
            let place = fire + side;
            let block = self.world.block(place);
            if self.luck() % 100 >= block.burning() / 3 {
                continue;
            }
            if block == Block::Tnt {
                self.light(place, SECONDS_OF_FUSE);
                continue;
            }
            // It is gone, and the fire often takes its place.
            let next = match self.luck().is_multiple_of(3) {
                true => Block::Air,
                false => Block::Fire,
            };
            self.set_block(place, next);
            self.drop_floating(place);
        }
        if self.fires.0.len() >= MOST_FIRES {
            return;
        }
        // Flames mostly go up.
        for _ in 0..3 {
            let luck = self.luck() as i32;
            let offset = IVec3::new(luck % 3 - 1, luck / 3 % 6 - 1, luck / 18 % 3 - 1);
            let place = fire + offset;
            let feeds = world::fuel_around(&self.world, place);
            if self.world.block(place) == Block::Air && self.luck() % 200 < feeds {
                self.set_block(place, Block::Fire);
            }
        }
    }
}
