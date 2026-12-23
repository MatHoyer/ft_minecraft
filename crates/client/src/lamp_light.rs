use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, Column, WORLD_HEIGHT, World, split};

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
    /// Of what shines.
    pub const FULL: Self = Self {
        sky: 255,
        lamp: 255,
    };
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
    /// In x, then z, then y order. Empty without lamps.
    levels: Vec<u8>,
    corner: IVec3,
}

/// Of what we keep.
const SIDE: i32 = CHUNK_SIZE + 2;
/// Of what we look at: light can come from this far.
const WIDE: i32 = SIDE + 2 * BRIGHTEST;
/// No light yet, but it can get there.
const OPEN: u8 = 0;
const WALL: u8 = 255;

impl LampLight {
    /// `lamps` are those of the column and the 8 around it.
    pub fn new(world: &World, column: IVec2, lamps: &[IVec3]) -> Self {
        let heights = || lamps.iter().map(|lamp| lamp.y);
        let (Some(low), Some(high)) = (heights().min(), heights().max()) else {
            return Self::default();
        };
        let low = (low - BRIGHTEST).max(0);
        let height = (high + BRIGHTEST).min(WORLD_HEIGHT - 1) - low + 1;
        let margin = IVec3::new(1 + BRIGHTEST, 0, 1 + BRIGHTEST);
        let corner = IVec3::new(column.x * CHUNK_SIZE, low, column.y * CHUNK_SIZE) - margin;
        let size = IVec3::new(WIDE, height, WIDE);
        let index = |local: IVec3| ((local.y * WIDE + local.z) * WIDE + local.x) as usize;

        let mut levels = vec![OPEN; size.element_product() as usize];
        fill_walls(world, corner, size, &mut levels);
        // The brightest first, so that each block is only visited once.
        let mut next: Vec<Vec<IVec3>> = vec![Vec::new(); BRIGHTEST as usize + 1];
        for lamp in lamps {
            let local = lamp - corner;
            if local.cmpge(IVec3::ZERO).all() && local.cmplt(size).all() {
                next[world.block(*lamp).light() as usize].push(local);
                levels[index(local)] = OPEN;
            }
        }
        for level in (1..=BRIGHTEST).rev() {
            for local in std::mem::take(&mut next[level as usize]) {
                let place = &mut levels[index(local)];
                if *place != OPEN {
                    continue;
                }
                *place = level as u8;
                for side in [IVec3::X, IVec3::Y, IVec3::Z] {
                    for near in [local + side, local - side] {
                        let is_inside = near.cmpge(IVec3::ZERO).all() && near.cmplt(size).all();
                        if is_inside && levels[index(near)] == OPEN {
                            next[level as usize - 1].push(near);
                        }
                    }
                }
            }
        }
        let kept = (0..height * SIDE * SIDE).map(|i| {
            let local = IVec3::new(i % SIDE, i / SIDE / SIDE, i / SIDE % SIDE);
            match levels[index(local + IVec3::new(BRIGHTEST, 0, BRIGHTEST))] {
                WALL => 0,
                level => level,
            }
        });
        Self {
            levels: kept.collect(),
            corner: corner + IVec3::new(BRIGHTEST, 0, BRIGHTEST),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    fn level(&self, position: IVec3) -> u8 {
        let local = position - self.corner;
        let is_outside = local.min_element() < 0 || local.x >= SIDE || local.z >= SIDE;
        if is_outside {
            return 0;
        }
        let index = (local.y * SIDE + local.z) * SIDE + local.x;
        self.levels.get(index as usize).copied().unwrap_or(0)
    }

    /// `position` is in the world. 0 is dark, 255 is next to a torch.
    pub fn at(&self, position: IVec3) -> u8 {
        (self.level(position) as i32 * 255 / BRIGHTEST) as u8
    }
}

/// Chunk by chunk: looking for the chunk of each block would be much slower.
fn fill_walls(world: &World, corner: IVec3, size: IVec3, levels: &mut [u8]) {
    let (first, last) = (split(corner).0, split(corner + size - 1).0);
    for y in first.y..=last.y {
        for z in first.z..=last.z {
            for x in first.x..=last.x {
                let position = IVec3::new(x, y, z);
                let Some(chunk) = world.chunk(position) else {
                    continue;
                };
                if chunk.is_only(Block::Air) {
                    continue;
                }
                let start = position * CHUNK_SIZE - corner;
                let from = start.max(IVec3::ZERO);
                let to = (start + CHUNK_SIZE).min(size);
                for y in from.y..to.y {
                    for z in from.z..to.z {
                        for x in from.x..to.x {
                            if chunk.get(IVec3::new(x, y, z) - start).is_opaque() {
                                levels[((y * WIDE + z) * WIDE + x) as usize] = WALL;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3Swizzles;
    use std::sync::Arc;
    use world::Chunk;

    #[test]
    fn no_block_is_too_bright() {
        let brightest = Block::ALL.map(Block::light).into_iter().max();
        assert_eq!(brightest.map(|light| light as i32), Some(BRIGHTEST));
    }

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
            light.level(lamp + away)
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
