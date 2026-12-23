//! Doors to the Nether: a frame of obsidian, lit with a fire. And the one to the
//! End: twelve frames, each with an eye.

use glam::IVec3;

use crate::{Block, World};

const LONGEST: i32 = 21;

impl Block {
    pub fn is_portal(self) -> bool {
        matches!(self, Self::Portal | Self::PortalAlongZ)
    }
}

/// Whether a portal still has something on each side.
pub fn is_portal_whole(world: &World, position: IVec3) -> bool {
    let portal = world.block(position);
    let along = if portal == Block::Portal {
        IVec3::X
    } else {
        IVec3::Z
    };
    [along, -along, IVec3::Y, IVec3::NEG_Y].iter().all(|side| {
        let next = world.block(position + side);
        next == portal || next == Block::Obsidian
    })
}

/// The portal that a fire would open: which block, and where. Empty without a
/// whole frame around.
pub fn open_portal(world: &World, fire: IVec3) -> (Block, Vec<IVec3>) {
    for (portal, along) in [(Block::Portal, IVec3::X), (Block::PortalAlongZ, IVec3::Z)] {
        let is_free = |place: IVec3| matches!(world.block(place), Block::Air | Block::Fire);
        let slide = |from: IVec3, step: IVec3| {
            let free = (0..LONGEST).take_while(|i| is_free(from + step * (i + 1)));
            from + step * free.count() as i32
        };
        let corner = slide(slide(fire, IVec3::NEG_Y), -along);
        let far = slide(corner, along);
        let width = (far - corner).element_sum() + 1;
        let height = slide(corner, IVec3::Y).y - corner.y + 1;
        if !(2..=LONGEST).contains(&width) || !(3..=LONGEST).contains(&height) {
            continue;
        }
        let at = |i: i32, y: i32| corner + along * i + IVec3::Y * y;
        let is_wall = |place| world.block(place) == Block::Obsidian;
        let inside: Vec<IVec3> = (0..width * height)
            .map(|i| at(i % width, i / width))
            .collect();
        let has_frame = (0..width).all(|i| is_wall(at(i, -1)) && is_wall(at(i, height)))
            && (0..height).all(|y| is_wall(at(-1, y)) && is_wall(at(width, y)));
        if has_frame && inside.iter().all(|place| is_free(*place)) {
            return (portal, inside);
        }
    }
    (Block::Air, Vec::new())
}

/// Around the middle of the portal to the End.
pub const END_FRAMES: [IVec3; 12] = {
    let mut frames = [IVec3::ZERO; 12];
    let mut i = 0;
    while i < 3 {
        let along = i as i32 - 1;
        frames[i] = IVec3::new(along, 0, -2);
        frames[i + 3] = IVec3::new(along, 0, 2);
        frames[i + 6] = IVec3::new(-2, 0, along);
        frames[i + 9] = IVec3::new(2, 0, along);
        i += 1;
    }
    frames
};

/// The middle of the portal that this frame completes.
pub fn end_portal(world: &World, frame: IVec3) -> Option<IVec3> {
    let is_full = |center: &IVec3| {
        END_FRAMES
            .iter()
            .all(|side| world.block(center + side) == Block::FullEndFrame)
    };
    END_FRAMES.iter().map(|side| frame - side).find(is_full)
}

/// The blocks of a new one of the usual size, from its lowest inner corner.
pub fn portal_blocks(corner: IVec3) -> impl Iterator<Item = (IVec3, Block)> {
    (0..4 * 5).map(move |i| {
        let (x, y) = (i % 4 - 1, i / 4 - 1);
        let is_inside = (0..2).contains(&x) && (0..3).contains(&y);
        let block = if is_inside {
            Block::Portal
        } else {
            Block::Obsidian
        };
        (corner + IVec3::new(x, y, 0), block)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chunk, Column};
    use glam::IVec2;
    use std::sync::Arc;

    #[test]
    fn a_fire_opens_whole_frames_only() {
        let mut world = World::default();
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        let corner = IVec3::new(10, 40, 10);
        for (place, block) in portal_blocks(corner) {
            if block == Block::Obsidian {
                world.set_block(place, block);
            }
        }
        let (portal, inside) = open_portal(&world, corner + IVec3::new(1, 1, 0));
        assert_eq!((portal, inside.len()), (Block::Portal, 6));
        for place in &inside {
            world.set_block(*place, portal);
        }
        assert!(inside.iter().all(|place| is_portal_whole(&world, *place)));
        world.set_block(corner - IVec3::X, Block::Air);
        assert!(!is_portal_whole(&world, corner));
        for place in inside {
            world.set_block(place, Block::Air);
        }
        assert!(open_portal(&world, corner).1.is_empty());
    }
}
