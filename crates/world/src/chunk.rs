use std::borrow::Cow;

use glam::IVec3;

use crate::{Block, CHUNK_SIZE, CHUNK_VOLUME};

/// Positions inside a chunk go from 0 to CHUNK_SIZE - 1 on each axis.
#[derive(Clone)]
pub struct Chunk(Storage);

/// Most chunks are only sky or only stone: those take no memory.
#[derive(Clone)]
enum Storage {
    Filled(Block),
    Mixed(Box<[Block; CHUNK_VOLUME]>),
}

impl Chunk {
    pub fn filled(block: Block) -> Self {
        Self(Storage::Filled(block))
    }

    /// Blocks in x, then z, then y order.
    pub fn from_blocks(blocks: Box<[Block; CHUNK_VOLUME]>) -> Self {
        if blocks.iter().all(|block| *block == blocks[0]) {
            Self::filled(blocks[0])
        } else {
            Self(Storage::Mixed(blocks))
        }
    }

    /// In the same order as `from_blocks`.
    pub fn to_blocks(&self) -> Cow<'_, [Block]> {
        match &self.0 {
            Storage::Filled(block) => vec![*block; CHUNK_VOLUME].into(),
            Storage::Mixed(blocks) => blocks.as_slice().into(),
        }
    }

    pub fn is_only(&self, block: Block) -> bool {
        matches!(self.0, Storage::Filled(only) if only == block)
    }

    /// Panics if the position is outside this chunk.
    pub fn get(&self, local: IVec3) -> Block {
        match &self.0 {
            Storage::Filled(block) => *block,
            Storage::Mixed(blocks) => blocks[index(local)],
        }
    }

    /// Panics if the position is outside this chunk.
    pub fn set(&mut self, local: IVec3, block: Block) {
        if let Storage::Filled(only) = self.0 {
            self.0 = Storage::Mixed(Box::new([only; CHUNK_VOLUME]));
        }
        if let Storage::Mixed(blocks) = &mut self.0 {
            blocks[index(local)] = block;
        }
    }

    pub fn contains(local: IVec3) -> bool {
        local.cmpge(IVec3::ZERO).all() && local.cmplt(IVec3::splat(CHUNK_SIZE)).all()
    }
}

fn index(local: IVec3) -> usize {
    debug_assert!(Chunk::contains(local), "{local} is outside the chunk");
    ((local.y * CHUNK_SIZE + local.z) * CHUNK_SIZE + local.x) as usize
}
