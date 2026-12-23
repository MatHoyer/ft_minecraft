//! Small houses on stilts in swamps, where witches live.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, FACINGS, SEA_LEVEL};

use crate::{
    Biome, Generator,
    features::{Draft, Random},
};

/// From the middle to the walls.
const HALF: i32 = 2;
/// Of the open part in front, past the wall.
const PORCH: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hut {
    /// The middle of its floor.
    pub center: IVec3,
    /// Toward the door.
    pub front: IVec3,
}

impl Hut {
    /// The one in this column, if there is one. All of it is inside.
    pub(crate) fn find(generator: &Generator, column: IVec2) -> Option<Self> {
        const RARITY: i32 = 14;
        let mut random = Random::new(generator.seed ^ 0xb7, column.x, 0, column.y);
        if random.range(1, RARITY) > 1 {
            return None;
        }
        let origin = column * CHUNK_SIZE;
        let margin = HALF + PORCH + 2;
        let mut along = |origin: i32| origin + random.range(margin, CHUNK_SIZE - 1 - margin);
        let (x, z) = (along(origin.x), along(origin.y));
        let surface = generator.surface(x, z);
        // Low, or its stilts would be buried.
        let is_nice = surface.biome == Biome::Swamp
            && (SEA_LEVEL - 6..SEA_LEVEL + 3).contains(&surface.ground);
        is_nice.then(|| Self {
            center: IVec3::new(x, surface.ground.max(SEA_LEVEL) + 3, z),
            front: FACINGS[random.range(0, 3) as usize],
        })
    }

    pub(crate) fn draw(&self, draft: &mut Draft) {
        let (middle, front, up) = (self.center, self.front, IVec3::Y);
        let along = IVec3::new(front.z, 0, front.x).abs();
        let end = front * (HALF + PORCH);
        // No tree goes through it.
        let side = along * (HALF + 1);
        let (back, ahead) = (-front * (HALF + 1), end + front);
        draft.fill(
            middle + back - side,
            middle + ahead + side + up * 5,
            Block::Air,
        );

        let side = along * HALF;
        draft.fill(
            middle - front * HALF - side,
            middle + end + side,
            Block::Planks,
        );
        let corner = (along + front) * HALF;
        let other = (along - front) * HALF;
        draft.fill(
            middle - corner + up,
            middle + corner + up * 3,
            Block::Planks,
        );
        let inside = (along + front) * (HALF - 1);
        draft.fill(middle - inside + up, middle + inside + up * 3, Block::Air);
        // The stilts go through the water, down to the ground.
        let posts = [corner, -corner, other, -other];
        for post in posts.map(|post| middle + post) {
            draft.fill(post, post + up * 3, Block::OakLog);
            draft.fill_down(post - up, Block::OakLog);
        }
        for post in [end - side, end + side].map(|post| middle + post) {
            draft.fill_down(post - up, Block::OakLog);
        }
        for step in 0..HALF {
            let side = along * (HALF + 1 - step * 2) + up * (4 + step);
            let front = front * (HALF + 1 - step * 2);
            draft.fill(
                middle - front - side.with_y(-side.y),
                middle + front + side,
                Block::Planks,
            );
        }

        let mut put = |place: IVec3, block: Block| draft.fill(place, place, block);
        let door = middle + front * HALF + up;
        put(door, Block::Air);
        put(door + up, Block::Air);
        for window in [along, -along] {
            put(middle + window * HALF + up * 2, Block::Air);
        }
        put(middle - front + along + up, Block::CraftingTable);
        put(middle - front - along + up * 3, Block::Cobweb);
        // A ladder on one more post, to get there.
        draft.fill_down(middle + end - up, Block::OakLog);
        let mut rung = middle + end + front;
        while let Some(place) = draft.at(rung)
            && !place.is_opaque()
        {
            *place = Block::Ladder.facing_to(front);
            rung -= up;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn huts_stand_in_swamps_and_can_be_entered() {
        let generator = Generator::new(42);
        let huts: Vec<_> = (0..10_000)
            .map(|i| IVec2::new(i % 100 - 50, i / 100 - 50))
            .filter_map(|column| Some((column, generator.hut(column)?)))
            .collect();
        println!("{} huts in 10000 columns", huts.len());
        assert!((10..300).contains(&huts.len()), "{}", huts.len());
        for (column, hut) in huts.iter().take(12) {
            let blocks = generator.column(*column);
            let block_at = |place: IVec3| {
                let (chunk, local) = world::split(place);
                assert_eq!(IVec2::new(chunk.x, chunk.z), *column, "crosses a border");
                blocks[chunk.y as usize].get(local)
            };
            let at = |ahead: i32, y: i32| hut.center + hut.front * ahead + IVec3::Y * y;
            for ahead in 0..=HALF + PORCH {
                assert_eq!(block_at(at(ahead, 0)), Block::Planks);
                assert_eq!(block_at(at(ahead, 1)), Block::Air);
                assert_eq!(block_at(at(ahead, 2)), Block::Air);
            }
            assert_eq!(block_at(at(-HALF, 1)), Block::Planks);
            assert_eq!(block_at(at(0, 4)), Block::Planks, "a roof");
            // Down to the ground.
            let mut rung = at(HALF + PORCH + 1, 0);
            let mut rungs = 0;
            while block_at(rung).base() == Block::Ladder {
                (rung, rungs) = (rung - IVec3::Y, rungs + 1);
            }
            assert!(rungs > 1 && block_at(rung).is_opaque(), "{rungs}");
        }
    }
}
