mod noise;

use std::sync::Arc;

use glam::IVec2;
use noise::{fractal2, smoothstep};
use world::{Block, CHUNK_SIZE, CHUNK_VOLUME, COLUMN_CHUNKS, Chunk, Column, WORLD_HEIGHT};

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
        let height = 72.0 + hills * 22.0 + mountains * ridges.max(0.0) * 110.0;
        (height as i32).clamp(1, WORLD_HEIGHT - 32)
    }

    pub fn column(&self, position: IVec2) -> Column {
        let origin = position * CHUNK_SIZE;
        let mut chunks: [Box<[Block; CHUNK_VOLUME]>; COLUMN_CHUNKS] =
            std::array::from_fn(|_| Box::new([Block::Air; CHUNK_VOLUME]));
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let ground = self.ground(origin.x + x, origin.y + z);
                for y in 0..=ground {
                    let index = ((y % CHUNK_SIZE * CHUNK_SIZE + z) * CHUNK_SIZE + x) as usize;
                    chunks[(y / CHUNK_SIZE) as usize][index] = match ground - y {
                        0 if ground > 140 => Block::Snow,
                        0 if ground < 60 => Block::Sand,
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
}
