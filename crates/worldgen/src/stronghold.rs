//! Corridors of stone bricks deep underground, around the portal to the End.

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use world::{Block, CHUNK_SIZE};

use crate::{
    features::{Draft, Random},
    noise::hash,
};

/// There is one in each square of this many columns.
const SQUARE: i32 = 48;
/// Between two rooms. There are 3 x 3 of them.
const APART: i32 = 44;
const FLOOR: i32 = 20;

pub struct Stronghold {
    /// The middle of the portal, at the height of the floor.
    pub center: IVec3,
    seed: u32,
}

impl Stronghold {
    /// The only one that can cross this column.
    pub fn near(seed: u32, column: IVec2) -> Self {
        let square = column.div_euclid(IVec2::splat(SQUARE));
        let mut random = Random::new(seed ^ 0x31, square.x, 0, square.y);
        let size = SQUARE * CHUNK_SIZE;
        // All of it stays in its square.
        let margin = APART + 10;
        let mut along = |square: i32| square * size + random.range(margin, size - 1 - margin);
        Self {
            center: IVec3::new(along(square.x), FLOOR, along(square.y)),
            seed,
        }
    }

    /// Where eyes of ender go.
    pub fn closest(seed: u32, position: DVec3) -> Self {
        let column = world::split(position.floor().as_ivec3()).0.xz();
        let away = |stronghold: &Self| {
            let line = stronghold.center.as_dvec3() - position;
            line.with_y(0.0).length_squared()
        };
        world::columns_around(1)
            .into_iter()
            .map(|side| Self::near(seed, column + side * SQUARE))
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .unwrap_or_else(|| Self::near(seed, column))
    }

    /// Around the portal, not including the corners.
    pub fn frames(&self) -> impl Iterator<Item = IVec3> {
        let center = self.center + IVec3::Y;
        world::END_FRAMES.iter().map(move |side| center + side)
    }

    /// In the rooms on two sides.
    pub fn chests(&self) -> [IVec3; 4] {
        [(-1, -1), (1, 0), (0, 1), (-1, 1)]
            .map(|(x, z)| self.center + IVec3::new(x, 0, z) * APART + IVec3::new(3, 1, 3))
    }

    /// Of silverfish, beside the portal.
    pub fn spawner(&self) -> IVec3 {
        self.center + IVec3::new(3, 1, 5)
    }

    pub fn draw(&self, draft: &mut Draft) {
        let lines = [-1, 0, 1];
        let rooms = || {
            lines
                .into_iter()
                .flat_map(|x| lines.map(|z| IVec3::new(x, 0, z)))
        };
        // Far from here there is nothing to do.
        let corner = IVec3::new(draft.origin.x, FLOOR, draft.origin.y);
        let line = corner + IVec3::new(CHUNK_SIZE, 0, CHUNK_SIZE) / 2 - self.center;
        if line.abs().max_element() > APART + 10 + CHUNK_SIZE {
            return;
        }
        // All walls first, then what is inside: they open into each other.
        for (block, wall) in [(Block::StoneBrick, 1), (Block::Air, 0)] {
            let up = IVec3::Y;
            for line in lines {
                for along in [IVec3::X, IVec3::Z] {
                    let across = IVec3::new(along.z, 0, along.x);
                    let middle = self.center + across * line * APART;
                    let end = along * APART + across * (1 + wall);
                    draft.fill(
                        middle - end + up * (1 - wall),
                        middle + end + up * (3 + wall),
                        block,
                    );
                }
            }
            for room in rooms() {
                let (wide, high) = if room == IVec3::ZERO { (6, 6) } else { (5, 4) };
                let middle = self.center + room * APART;
                let side = IVec3::new(1, 0, 1) * (wide + wall);
                draft.fill(
                    middle - side + up * (1 - wall),
                    middle + side + up * (high + wall),
                    block,
                );
            }
        }
        for room in rooms() {
            let middle = self.center + room * APART;
            if room != IVec3::ZERO {
                draft.fill(middle + IVec3::Y, middle + IVec3::Y * 4, Block::StoneBrick);
            }
            for (x, z) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
                let torch = middle + IVec3::new(x * 4, 1, z * 4);
                draft.fill(torch, torch, Block::Torch);
            }
        }
        for chest in self.chests() {
            draft.fill(chest, chest, Block::Chest);
        }
        draft.fill(self.spawner(), self.spawner(), Block::Spawner);
        // Something lives in a few of the bricks.
        for i in 0..CHUNK_SIZE * CHUNK_SIZE * 8 {
            let place = corner + IVec3::new(i % CHUNK_SIZE, i / 1024, i / CHUNK_SIZE % CHUNK_SIZE);
            let luck = hash(self.seed ^ 0x33, place.x, place.y, place.z);
            if luck.is_multiple_of(20)
                && let Some(block) = draft.at(place)
                && *block == Block::StoneBrick
            {
                *block = Block::InfestedStoneBrick;
            }
        }
        let side = IVec3::new(1, 0, 1);
        draft.fill(self.center - side, self.center + side, Block::Lava);
        for frame in self.frames() {
            let has_eye = hash(self.seed ^ 0x32, frame.x, frame.y, frame.z).is_multiple_of(10);
            let block = if has_eye {
                Block::FullEndFrame
            } else {
                Block::EndFrame
            };
            draft.fill(frame, frame, block);
        }
    }
}
