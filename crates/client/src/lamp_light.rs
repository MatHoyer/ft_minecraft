use std::collections::HashMap;

use glam::{IVec2, IVec3, Vec3Swizzles};
use world::{Block, CHUNK_SIZE, Column, World};

/// Light loses 1 per block, from at most this.
pub const BRIGHTEST: i32 = 14;

/// What reaches a place, up to 255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub sky: u8,
    pub lamp: u8,
}

impl Light {
    pub const DAY: Self = Self { sky: 255, lamp: 0 };
}

/// Where the wanted blocks of a column are.
pub fn find(position: IVec2, column: &Column, wanted: impl Fn(Block) -> bool) -> Vec<IVec3> {
    let mut found = Vec::new();
    for (y, chunk) in column.iter().enumerate() {
        if chunk.is_only(Block::Air) {
            continue;
        }
        let corner = IVec3::new(position.x, y as i32, position.y) * CHUNK_SIZE;
        for (i, block) in chunk.to_blocks().iter().enumerate() {
            if wanted(*block) {
                let i = i as i32;
                let (x, z) = (i % CHUNK_SIZE, i / CHUNK_SIZE % CHUNK_SIZE);
                found.push(corner + IVec3::new(x, i / CHUNK_SIZE / CHUNK_SIZE, z));
            }
        }
    }
    found
}

/// The light of lamps in a column and one block around it, spread like in
/// Minecraft: it goes around walls, not through them.
#[derive(Default)]
pub struct LampLight {
    levels: HashMap<IVec3, u8>,
}

impl LampLight {
    /// `lamps` are those of the column and the 8 around it.
    pub fn new(world: &World, column: IVec2, lamps: &[IVec3]) -> Self {
        let corner = column * CHUNK_SIZE;
        // How far a block is from what we keep.
        let away = |position: IVec3| {
            let place = position.xz() - corner;
            let outside = (IVec2::NEG_ONE - place).max(place - CHUNK_SIZE);
            outside.max(IVec2::ZERO).element_sum()
        };
        let mut levels = HashMap::new();
        // The brightest first, so that each block is only visited once.
        let mut next: Vec<Vec<IVec3>> = vec![Vec::new(); BRIGHTEST as usize + 1];
        for lamp in lamps {
            next[world.block(*lamp).light() as usize].push(*lamp);
        }
        for level in (1..=BRIGHTEST).rev() {
            for position in std::mem::take(&mut next[level as usize]) {
                if levels.contains_key(&position) || away(position) >= level {
                    continue;
                }
                levels.insert(position, level as u8);
                for side in [IVec3::X, IVec3::Y, IVec3::Z] {
                    for neighbour in [position + side, position - side] {
                        if !world.block(neighbour).is_opaque() {
                            next[level as usize - 1].push(neighbour);
                        }
                    }
                }
            }
        }
        levels.retain(|position, _| away(*position) == 0);
        Self { levels }
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// `position` is in the world. 0 is dark, 255 is next to a torch.
    pub fn at(&self, position: IVec3) -> u8 {
        let level = self.levels.get(&position).copied().unwrap_or(0);
        (level as i32 * 255 / BRIGHTEST) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use world::Chunk;

    #[test]
    fn light_goes_around_walls_and_into_the_next_column() {
        let mut world = World::default();
        for x in 0..2 {
            let air = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            world.columns.insert(IVec2::new(x, 0), air);
        }
        let lamp = IVec3::new(29, 100, 5);
        world.set_block(lamp, Block::Torch);
        let lamps = find(IVec2::ZERO, &world.columns[&IVec2::ZERO], |b| b.light() > 0);
        assert_eq!(lamps, [lamp]);
        let level = |world: &World, away: IVec3| {
            let column = (lamp + away).div_euclid(IVec3::splat(CHUNK_SIZE)).xz();
            let light = LampLight::new(world, column, &lamps);
            light.levels.get(&(lamp + away)).copied().unwrap_or(0)
        };
        assert_eq!(level(&world, IVec3::ZERO), 14);
        assert_eq!(level(&world, IVec3::X * 10), 4);
        assert_eq!(level(&world, IVec3::X * 14), 0);
        for z in 4..7 {
            for y in 99..102 {
                world.set_block(IVec3::new(30, y, z), Block::Stone);
            }
        }
        assert_eq!(level(&world, IVec3::X), 0, "inside the wall");
        assert_eq!(level(&world, IVec3::X * 2), 14 - 2 - 2 * 2, "around it");
    }
}
