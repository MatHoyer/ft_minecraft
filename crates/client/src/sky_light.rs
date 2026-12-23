use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, WORLD_HEIGHT, World};

/// How far under the ground the light of the sky fades away.
const FADE_BLOCKS: f32 = 14.0;
const DARKEST: f32 = 0.06;
/// The light also comes a bit from the sides.
const SPREAD: i32 = 4;
/// Faces look one block outside of their chunk.
const SIZE: i32 = CHUNK_SIZE + 2;

/// Tells how dark caves are, from the height of the ground above them.
///
/// shortcut: a guess from depth, not real light spreading. Replace it with a
/// flood fill when lamps or torches exist.
pub struct SkyLight {
    /// Height of the first block that sees the sky, and its average around.
    heights: Vec<(f32, f32)>,
}

impl SkyLight {
    /// For a column whose neighbours are all in `world`.
    pub fn new(world: &World, column: IVec2) -> Self {
        let origin = column * CHUNK_SIZE;
        let top_at = |x: i32, z: i32| {
            // The diagonal neighbours are not there: use the closest one that is.
            let x = if (0..CHUNK_SIZE).contains(&z) {
                x
            } else {
                x.clamp(0, CHUNK_SIZE - 1)
            };
            let mut position = IVec3::new(origin.x + x, WORLD_HEIGHT, origin.y + z);
            while position.y > 0 {
                if world.block(position - IVec3::Y) != Block::Air {
                    break;
                }
                position.y -= 1;
            }
            position.y as f32
        };
        let wide = SIZE + 2 * SPREAD;
        let tops: Vec<f32> = (0..wide * wide)
            .map(|i| top_at(i % wide - SPREAD - 1, i / wide - SPREAD - 1))
            .collect();
        let heights = (0..SIZE * SIZE)
            .map(|i| {
                let (x, z) = (i % SIZE, i / SIZE);
                let side = 2 * SPREAD + 1;
                let sum: f32 = (0..side)
                    .map(|dz| {
                        let start = ((z + dz) * wide + x) as usize;
                        tops[start..start + side as usize].iter().sum::<f32>()
                    })
                    .sum();
                let own = tops[((z + SPREAD) * wide + x + SPREAD) as usize];
                (own, sum / (side * side) as f32)
            })
            .collect();
        Self { heights }
    }

    /// Light in a block that is not solid. x and z are inside the column, y is
    /// in the world. 0 is dark, 255 is full daylight.
    pub fn at(&self, position: IVec3) -> u8 {
        let (own, average) = self.heights[((position.z + 1) * SIZE + position.x + 1) as usize];
        let y = position.y as f32;
        if y >= own {
            return 255;
        }
        let depth = (own - y).min((average - y).max(1.0));
        ((1.0 - depth / FADE_BLOCKS).max(DARKEST) * 255.0) as u8
    }
}
