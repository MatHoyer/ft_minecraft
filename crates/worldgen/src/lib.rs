mod noise;

use std::sync::Arc;

use glam::{DVec3, IVec2};
use noise::{fractal2, noise3, smoothstep};
use world::{
    Block, CHUNK_SIZE, CHUNK_VOLUME, COLUMN_CHUNKS, Chunk, Column, SEA_LEVEL, WORLD_HEIGHT,
};

/// Creates the world. The same seed always gives the same world.
#[derive(Clone, Copy)]
pub struct Generator {
    seed: u32,
}

impl Generator {
    pub fn new(seed: u32) -> Self {
        Self { seed }
    }

    /// Height of the highest ground block.
    pub fn ground(&self, x: i32, z: i32) -> i32 {
        let (x, z) = (x as f64, z as f64);
        let hills = fractal2(self.seed, x / 220.0, z / 220.0, 5);
        let mountains = smoothstep(0.0, 0.5, fractal2(self.seed ^ 1, x / 900.0, z / 900.0, 3));
        // Folding the noise around zero turns its smooth bumps into sharp ridges.
        let ridges = 1.0 - fractal2(self.seed ^ 2, x / 260.0, z / 260.0, 5).abs() * 2.0;
        let height = 70.0 + hills * 26.0 + mountains * ridges.max(0.0) * 110.0;
        (height as i32).clamp(1, WORLD_HEIGHT - 32)
    }

    /// A dry place close to the center of the world, on top of the ground.
    pub fn spawn(&self) -> DVec3 {
        let (x, y, z) = (0..10_000)
            .map(|i| (i % 100 * 8, i / 100 * 8))
            .map(|(x, z)| (x, self.ground(x, z), z))
            .find(|(x, y, z)| (SEA_LEVEL + 2..110).contains(y) && !self.is_cave(*x, *y, *z, *y))
            .unwrap_or((0, WORLD_HEIGHT, 0));
        DVec3::new(x as f64 + 0.5, y as f64 + 1.1, z as f64 + 0.5)
    }

    /// Caves are where two noises are both close to zero. Each of these places
    /// is a winding sheet, and two sheets cross along a winding tunnel.
    pub fn is_cave(&self, x: i32, y: i32, z: i32, ground: i32) -> bool {
        // Near water, keep a floor: water doesn't flow, so it would hang in the air.
        let near_water = ground < SEA_LEVEL + 6 && y > ground.min(SEA_LEVEL) - 8;
        if y < 4 || near_water {
            return false;
        }
        let (x, y, z) = (x as f64, y as f64, z as f64);
        let sheet = |seed| noise3(self.seed ^ seed, x / 80.0, y / 50.0, z / 80.0);
        // Tunnels get wider and narrower along the way.
        let first = sheet(3).abs();
        if first > 0.12 {
            return false;
        }
        let width = 0.075 + 0.045 * noise3(self.seed ^ 5, x / 60.0, y / 60.0, z / 60.0);
        first < width && sheet(4).abs() < width
    }

    pub fn column(&self, position: IVec2) -> Column {
        let origin = position * CHUNK_SIZE;
        let mut chunks: [Box<[Block; CHUNK_VOLUME]>; COLUMN_CHUNKS] =
            std::array::from_fn(|_| Box::new([Block::Air; CHUNK_VOLUME]));
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let ground = self.ground(origin.x + x, origin.y + z);
                for y in 0..=ground.max(SEA_LEVEL) {
                    if y <= ground && self.is_cave(origin.x + x, y, origin.y + z, ground) {
                        continue;
                    }
                    let index = ((y % CHUNK_SIZE * CHUNK_SIZE + z) * CHUNK_SIZE + x) as usize;
                    chunks[(y / CHUNK_SIZE) as usize][index] = match ground - y {
                        ..0 => Block::Water,
                        0 if ground > 140 => Block::Snow,
                        0 if ground <= SEA_LEVEL + 1 => Block::Sand,
                        0 => Block::Grass,
                        1..4 if ground <= 140 => Block::Dirt,
                        _ => Block::Stone,
                    };
                }
            }
        }
        chunks.map(|blocks| Arc::new(Chunk::from_blocks(blocks)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec3;
    use world::World;

    #[test]
    fn same_seed_same_world() {
        let world = |seed| {
            let position = IVec2::new(-3, 70_000);
            let mut world = World::default();
            world
                .columns
                .insert(position, Generator::new(seed).column(position));
            let origin = position * CHUNK_SIZE;
            (0..CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT)
                .map(|i| IVec3::new(origin.x + i % 32, i / 1024, origin.y + i / 32 % 32))
                .map(|position| world.block(position))
                .collect::<Vec<_>>()
        };
        assert!(world(42) == world(42));
        assert!(world(42) != world(43));
    }

    #[test]
    fn caves_are_common_and_open_to_the_surface() {
        let generator = Generator::new(42);
        let (mut underground, mut caves, mut entrances) = (0, 0, 0);
        for i in 0..40_000 {
            let (x, z) = (i % 200 * 3, i / 200 * 3);
            let ground = generator.ground(x, z);
            entrances += generator.is_cave(x, ground, z, ground) as i32;
            for y in (4..ground).step_by(4) {
                underground += 1;
                caves += generator.is_cave(x, y, z, ground) as i32;
            }
        }
        let share = caves as f32 / underground as f32;
        assert!((0.01..0.10).contains(&share), "{share}");
        assert!(entrances > 100, "{entrances}");
    }
}
