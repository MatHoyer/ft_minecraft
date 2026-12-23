use std::collections::HashMap;

use glam::IVec3;

/// Chunks are cubes of this many blocks per side.
pub const CHUNK_SIZE: i32 = 32;
pub const CHUNK_VOLUME: usize = CHUNK_SIZE.pow(3) as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Air,
    Grass,
    Dirt,
    Stone,
}

/// Positions inside a chunk go from 0 to CHUNK_SIZE - 1 on each axis.
pub struct Chunk {
    blocks: Box<[Block; CHUNK_VOLUME]>,
}

impl Chunk {
    pub fn empty() -> Self {
        Self {
            blocks: Box::new([Block::Air; CHUNK_VOLUME]),
        }
    }

    /// None if the position is outside this chunk.
    pub fn get(&self, local: IVec3) -> Option<Block> {
        Self::contains(local).then(|| self.blocks[Self::index(local)])
    }

    /// Panics if the position is outside this chunk.
    pub fn set(&mut self, local: IVec3, block: Block) {
        assert!(Self::contains(local), "{local} is outside the chunk");
        self.blocks[Self::index(local)] = block;
    }

    fn contains(local: IVec3) -> bool {
        local.cmpge(IVec3::ZERO).all() && local.cmplt(IVec3::splat(CHUNK_SIZE)).all()
    }

    fn index(local: IVec3) -> usize {
        ((local.y * CHUNK_SIZE + local.z) * CHUNK_SIZE + local.x) as usize
    }
}

/// The loaded chunks. Keys are chunk positions: block position / CHUNK_SIZE.
#[derive(Default)]
pub struct World {
    pub chunks: HashMap<IVec3, Chunk>,
}

impl World {
    /// Air where no chunk is loaded.
    pub fn block(&self, position: IVec3) -> Block {
        let size = IVec3::splat(CHUNK_SIZE);
        // Euclid, because -1 / 32 is 0 but block -1 belongs to chunk -1.
        self.chunks
            .get(&position.div_euclid(size))
            .and_then(|chunk| chunk.get(position.rem_euclid(size)))
            .unwrap_or(Block::Air)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_blocks_at_negative_positions() {
        let mut chunk = Chunk::empty();
        chunk.set(IVec3::new(31, 0, 5), Block::Stone);
        let mut world = World::default();
        world.chunks.insert(IVec3::new(-1, 0, -2), chunk);

        assert_eq!(world.block(IVec3::new(-1, 0, -59)), Block::Stone);
        assert_eq!(world.block(IVec3::new(0, 0, -59)), Block::Air);
        assert_eq!(world.block(IVec3::new(-1, 0, -58)), Block::Air);
    }
}
