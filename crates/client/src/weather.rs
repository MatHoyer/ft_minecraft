//! What falls from the sky, and how dark it gets.

use glam::DVec3;
use world::{Block, World};
use worldgen::{Biome, Fall};

/// For the sky to change completely.
const SECONDS_TO_CHANGE: f32 = 6.0;
const SECONDS_OF_BOLT: f64 = 0.5;
/// Drops are only drawn this close.
const REACH: i32 = 11;
/// They start again from the top after falling this far.
const FALL: f64 = 14.0;
const PER_COLUMN: u32 = 4;
/// Closer to our eyes, one would look like a pole.
const CLOSEST: f64 = 1.8;

#[derive(Default)]
pub struct Weather {
    /// From the server.
    pub rains: bool,
    pub thunders: bool,
    pub biome: u8,
    /// How dark the sky is, up to 1.
    pub gloom: f32,
    /// How much falls here, up to 1.
    amount: f32,
    /// Seconds since we joined.
    age: f64,
    /// Where lightning struck, and the seconds left to see it.
    bolts: Vec<(DVec3, f64)>,
}

impl Weather {
    // shortcut: the biome we are in decides for the few blocks around, ask for
    // each column if the borders of deserts look wrong.
    fn fall(&self, y: f64) -> Fall {
        let biome = Biome::ALL.get(self.biome as usize);
        biome.map_or(Fall::Nothing, |biome| biome.fall(y as i32))
    }

    pub fn update(&mut self, eyes: DVec3, seconds: f64) {
        let gloom = match (self.rains, self.thunders) {
            (false, _) => 0.0,
            (true, false) => 0.7,
            (true, true) => 1.0,
        };
        let falls = self.rains && self.fall(eyes.y) != Fall::Nothing;
        let step = seconds as f32 / SECONDS_TO_CHANGE;
        self.gloom += (gloom - self.gloom).clamp(-step, step);
        self.amount += (falls as u8 as f32 - self.amount).clamp(-step, step);
        self.age += seconds;
        self.bolts.retain_mut(|(_, left)| {
            *left -= seconds;
            *left > 0.0
        });
    }

    pub fn strike(&mut self, place: DVec3) {
        self.bolts.push((place, SECONDS_OF_BOLT));
    }

    pub fn bolts(&self) -> impl Iterator<Item = DVec3> {
        self.bolts.iter().map(|(place, _)| *place)
    }

    /// The light of the last bolt, up to 1. It fades, and never blinks.
    pub fn flash(&self) -> f32 {
        let last = self.bolts.iter().map(|(_, left)| *left).fold(0.0, f64::max);
        (last / SECONDS_OF_BOLT) as f32
    }

    /// How loud the rain is: less with a roof, nothing deep in a cave.
    pub fn loudness(&self, world: &World, eyes: DVec3) -> f32 {
        let is_open = |up: f64| world.sees_sky((eyes + DVec3::Y * up).floor().as_ivec3());
        let open = match (is_open(0.0), is_open(10.0)) {
            (true, _) => 1.0,
            (false, true) => 0.4,
            (false, false) => 0.0,
        };
        let is_rain = self.fall(eyes.y) != Fall::Snow;
        self.amount * open * if is_rain { 1.0 } else { 0.15 }
    }

    /// Where each drop is now, and whether it is snow.
    pub fn drops(&self, world: &World, eyes: DVec3) -> Vec<(DVec3, bool)> {
        if self.amount <= 0.0 {
            return Vec::new();
        }
        let is_snow = self.fall(eyes.y) == Fall::Snow;
        let speed = if is_snow { 2.2 } else { 19.0 };
        let center = eyes.floor().as_ivec3();
        let side = 2 * REACH + 1;
        let mut drops = Vec::new();
        for i in 0..side * side {
            let (x, z) = (center.x - REACH + i % side, center.z - REACH + i / side);
            if (x - center.x).pow(2) + (z - center.z).pow(2) > REACH * REACH {
                continue;
            }
            for number in 0..PER_COLUMN {
                let luck = random(x, z, number);
                let part = |shift: u32| ((luck >> shift) & 255) as f64 / 256.0;
                if part(0) as f32 >= self.amount {
                    continue;
                }
                let height = part(8) * FALL - self.age * speed;
                let low = eyes.y - FALL * 0.45;
                let mut place = DVec3::new(
                    x as f64 + part(16),
                    low + (height - low).rem_euclid(FALL),
                    z as f64 + part(24),
                );
                if is_snow {
                    let turn = self.age + part(24) * 6.0;
                    place += DVec3::new(turn.sin(), 0.0, turn.cos()) * 0.3;
                }
                if (place - eyes).with_y(0.0).length() < CLOSEST {
                    continue;
                }
                let block = place.floor().as_ivec3();
                if world.block(block) == Block::Air && world.sees_sky(block) {
                    drops.push((place, is_snow));
                }
            }
        }
        drops
    }
}

fn random(x: i32, z: i32, number: u32) -> u32 {
    let mixed = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (z as u32).wrapping_mul(0x85eb_ca77)
        ^ number.wrapping_mul(0xc2b2_ae3d);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed ^ (mixed >> 13)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{IVec2, IVec3};
    use std::sync::Arc;
    use world::Chunk;

    #[test]
    fn rain_falls_outside_only_and_not_in_deserts() {
        let mut world = World::default();
        for column in world::columns_around(1) {
            let air = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            world.columns.insert(column, air);
        }
        assert!(world.columns.contains_key(&IVec2::ZERO));
        for i in 0..32 * 32 {
            world.set_block(IVec3::new(i % 32, 40, i / 32), Block::Stone);
        }
        let eyes = DVec3::new(16.5, 45.0, 16.5);
        let mut weather = Weather {
            rains: true,
            biome: Biome::Plains as u8,
            ..Default::default()
        };
        assert!(weather.drops(&world, eyes).is_empty());
        for _ in 0..70 {
            weather.update(eyes, 0.1);
        }
        let drops = weather.drops(&world, eyes);
        assert!((400..1600).contains(&drops.len()), "{}", drops.len());
        assert!(drops.iter().all(|(place, snow)| place.y > 41.0 && !snow));
        assert_eq!(weather.loudness(&world, eyes), 1.0);
        let inside = eyes - DVec3::Y * 8.0;
        assert_eq!(weather.loudness(&world, inside), 0.4);
        assert_eq!(weather.loudness(&world, inside - DVec3::Y * 20.0), 0.0);

        weather.strike(eyes);
        assert_eq!(weather.flash(), 1.0);
        weather.biome = Biome::Desert as u8;
        for _ in 0..70 {
            weather.update(eyes, 0.1);
        }
        assert!(weather.drops(&world, eyes).is_empty() && weather.gloom > 0.6);
        assert_eq!(weather.flash(), 0.0);
    }
}
