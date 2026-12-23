mod block;
mod chunk;
mod items;
mod physics;
mod pool;
mod recipes;
mod smelting;

use std::{collections::HashMap, sync::Arc};

use glam::{IVec2, IVec3, Vec3Swizzles};

pub use block::Block;
pub use chunk::Chunk;
pub use items::Tool;
pub use physics::{Body, Hit, Motion};
pub use pool::{Pool, background_threads};
pub use recipes::{RECIPES, Recipe};
pub use smelting::SECONDS_TO_SMELT;

/// Chunks are cubes of this many blocks per side.
pub const CHUNK_SIZE: i32 = 32;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE.pow(3) as usize;
/// Chunks are always loaded by full columns, from the bottom to the top.
pub const COLUMN_CHUNKS: usize = 8;
pub const WORLD_HEIGHT: i32 = CHUNK_SIZE * COLUMN_CHUNKS as i32;
/// Water fills everything up to this height, included.
pub const SEA_LEVEL: i32 = 64;
/// The world is 5 million blocks wide on each axis, centered on 0.
pub const WORLD_LIMIT: i32 = 2_500_000;
/// How many columns away we see.
pub const VIEW_COLUMNS: i32 = 9;

pub type Column = [Arc<Chunk>; COLUMN_CHUNKS];

/// The loaded columns. Keys are column positions: block position / CHUNK_SIZE.
#[derive(Default)]
pub struct World {
    pub columns: HashMap<IVec2, Column>,
}

impl World {
    /// Air where nothing is loaded. Stone under the world, so nobody draws its bottom.
    pub fn block(&self, position: IVec3) -> Block {
        if position.y < 0 {
            return Block::Stone;
        }
        let (chunk, local) = split(position);
        self.chunk(chunk)
            .map_or(Block::Air, |chunk| chunk.get(local))
    }

    /// Returns false if nothing is loaded there.
    pub fn set_block(&mut self, position: IVec3, block: Block) -> bool {
        let (chunk, local) = split(position);
        let Some(chunk) = self
            .columns
            .get_mut(&chunk.xz())
            .and_then(|column| column.get_mut(chunk.y as usize))
        else {
            return false;
        };
        // Copies the chunk only if a background job is still reading it.
        Arc::make_mut(chunk).set(local, block);
        true
    }

    pub fn chunk(&self, position: IVec3) -> Option<&Arc<Chunk>> {
        self.columns
            .get(&position.xz())?
            .get(usize::try_from(position.y).ok()?)
    }

    /// A cheap copy of a column and those around it, for a background job.
    /// None if one of the 4 sides is not loaded. The corners can be missing.
    pub fn neighbourhood(&self, center: IVec2) -> Option<World> {
        let columns = [IVec2::ZERO, IVec2::X, IVec2::NEG_X, IVec2::Y, IVec2::NEG_Y]
            .into_iter()
            .map(|offset| {
                let position = center + offset;
                Some((position, self.columns.get(&position)?.clone()))
            })
            .collect::<Option<HashMap<_, _>>>()?;
        let mut world = World { columns };
        for corner in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let position = center + IVec2::from(corner);
            if let Some(column) = self.columns.get(&position) {
                world.columns.insert(position, column.clone());
            }
        }
        Some(world)
    }
}

/// The chunk a block is in, and its position inside that chunk.
pub fn split(position: IVec3) -> (IVec3, IVec3) {
    let size = IVec3::splat(CHUNK_SIZE);
    // Euclid, because -1 / 32 is 0 but block -1 belongs to chunk -1.
    (position.div_euclid(size), position.rem_euclid(size))
}

/// Offsets of the columns within `radius`, nearest first.
pub fn columns_around(radius: i32) -> Vec<IVec2> {
    let mut offsets: Vec<IVec2> = (-radius..=radius)
        .flat_map(|x| (-radius..=radius).map(move |z| IVec2::new(x, z)))
        // The half makes a rounder circle, without lonely tips on each axis.
        .filter(|offset| offset.length_squared() <= radius * (radius + 1))
        .collect();
    offsets.sort_by_key(|offset| offset.length_squared());
    offsets
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_blocks_at_negative_positions() {
        let mut world = World::default();
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::new(-1, -2), air);
        assert!(world.set_block(IVec3::new(-1, 40, -59), Block::Stone));

        assert_eq!(world.block(IVec3::new(-1, 40, -59)), Block::Stone);
        assert_eq!(world.block(IVec3::new(-1, 40, -58)), Block::Air);
        assert_eq!(world.block(IVec3::new(31, 40, -59)), Block::Air);
        assert!(!world.set_block(IVec3::new(0, 40, -59), Block::Stone));
        assert!(!world.set_block(IVec3::new(-1, WORLD_HEIGHT, -59), Block::Stone));
        assert!(!world.set_block(IVec3::new(-1, -1, -59), Block::Stone));
    }
}
