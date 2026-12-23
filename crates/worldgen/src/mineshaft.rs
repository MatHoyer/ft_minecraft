//! Abandoned mines: passages held by wood, with rails, webs, chests and spiders.

use std::collections::VecDeque;

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, FACINGS};

use crate::{
    Generator,
    features::{Draft, Random},
    noise::hash,
};

/// There is one in most squares of this many columns.
const SQUARE: i32 = 20;
const MOST_PASSAGES: usize = 45;
const LOWEST: i32 = 14;
const HIGHEST: i32 = 42;
/// Rock above the floor.
const ROOF: i32 = 9;
/// Between two frames of wood.
const APART: i32 = 5;
/// Of the room in the middle, from its center.
const ROOM: i32 = 4;

#[derive(Clone, Debug)]
struct Passage {
    /// The middle of its floor.
    start: IVec3,
    along: IVec3,
    length: i32,
    /// Blocks up at each step.
    slope: i32,
    /// Any number: what is in it.
    luck: u32,
}

impl Passage {
    fn floor(&self, step: i32) -> IVec3 {
        self.start + self.along * step + IVec3::Y * self.slope * step
    }

    fn across(&self) -> IVec3 {
        IVec3::new(self.along.z, 0, self.along.x)
    }

    fn spawner(&self) -> Option<IVec3> {
        let is_nest = self.slope == 0 && self.luck.is_multiple_of(9);
        is_nest.then(|| self.floor(self.length / 2) + IVec3::Y)
    }

    fn chest(&self) -> Option<IVec3> {
        let is_there = self.slope == 0 && (self.luck >> 8).is_multiple_of(4);
        is_there.then(|| self.floor(4) + self.across() + IVec3::Y)
    }
}

#[derive(Clone, Debug)]
pub struct Mineshaft {
    center: IVec3,
    passages: Vec<Passage>,
}

impl Mineshaft {
    /// Columns of the same square share their mine.
    pub fn square(column: IVec2) -> IVec2 {
        column.div_euclid(IVec2::splat(SQUARE))
    }

    /// The only one that can cross this column.
    pub(crate) fn near(generator: &Generator, column: IVec2) -> Option<Self> {
        let square = Self::square(column);
        let mut random = Random::new(generator.seed ^ 0xe1, square.x, 0, square.y);
        if random.range(0, 3) == 0 {
            return None;
        }
        let size = SQUARE * CHUNK_SIZE;
        let low = square * size;
        // All of it stays in its square.
        let is_inside = |place: IVec3| {
            let beside = place - IVec3::new(low.x, 0, low.y);
            let inside = ROOM + 2..size - ROOM - 2;
            inside.contains(&beside.x) && inside.contains(&beside.z)
        };
        let is_deep = |place: IVec3| {
            (LOWEST..=HIGHEST).contains(&place.y)
                && generator.surface(place.x, place.z).ground > place.y + ROOF
        };
        let mut along = |low: i32| low + random.range(size / 3, size * 2 / 3);
        let (x, z) = (along(low.x), along(low.y));
        let center = IVec3::new(x, random.range(20, 34), z);
        if !is_deep(center) {
            return None;
        }
        let mut passages = Vec::new();
        let mut ends: VecDeque<_> = FACINGS.map(|along| (center + along * ROOM, along)).into();
        while let Some((start, along)) = ends.pop_front()
            && passages.len() < MOST_PASSAGES
        {
            let passage = Passage {
                start,
                along,
                length: random.range(2, 6) * APART,
                slope: match random.range(0, 7) {
                    0 => 1,
                    1 => -1,
                    _ => 0,
                },
                luck: random.range(0, i32::MAX - 1) as u32,
            };
            let end = passage.floor(passage.length);
            let places = [end, passage.floor(passage.length / 2)];
            if !is_inside(end) || !places.into_iter().all(is_deep) {
                continue;
            }
            passages.push(passage);
            let across = IVec3::new(along.z, 0, along.x);
            for next in [along, across, -across] {
                if random.range(0, 9) < 7 {
                    ends.push_back((end, next));
                }
            }
        }
        Some(Self { center, passages })
    }

    pub fn spawners(&self) -> impl Iterator<Item = IVec3> {
        self.passages.iter().filter_map(Passage::spawner)
    }

    pub fn chests(&self) -> impl Iterator<Item = IVec3> {
        self.passages.iter().filter_map(Passage::chest)
    }

    pub(crate) fn draw(&self, seed: u32, draft: &mut Draft) {
        let middle = draft.origin + CHUNK_SIZE / 2;
        let is_near = |place: IVec3, reach: i32| {
            let away = (IVec2::new(place.x, place.z) - middle).abs();
            away.max_element() < reach + CHUNK_SIZE / 2 + 2
        };
        let near = || {
            let all = self.passages.iter();
            all.filter(|passage| is_near(passage.start, passage.length))
        };
        // First everything is dug, then filled: passages cross each other.
        if is_near(self.center, ROOM) {
            let side = IVec3::new(ROOM, 0, ROOM);
            let (low, high) = (self.center - side, self.center + side);
            draft.fill(low, high, Block::Dirt);
            draft.fill(low + IVec3::Y, high + IVec3::Y * 5, Block::Air);
        }
        for passage in near() {
            let height = 3 + passage.slope.abs();
            for step in 0..=passage.length {
                let floor = passage.floor(step);
                let (left, right) = (floor - passage.across(), floor + passage.across());
                draft.fill(left + IVec3::Y, right + IVec3::Y * height, Block::Air);
            }
        }
        for passage in near() {
            passage.fill(seed, draft);
        }
    }
}

impl Passage {
    fn fill(&self, seed: u32, draft: &mut Draft) {
        let across = self.across();
        let up = IVec3::Y;
        let luck_at = |place: IVec3| hash(seed ^ 0xe2, place.x, place.y, place.z);
        let has_rails = self.slope == 0 && self.luck >> 4 & 1 == 0;
        let rail = match self.along.x {
            0 => Block::Rail,
            _ => Block::RailEast,
        };
        let stairs = Block::PlankStairs.facing_to(self.along * self.slope.signum());
        for step in 0..=self.length {
            let floor = self.floor(step);
            for side in -1..=1 {
                let floor = floor + across * side;
                let is_lowest = step == if self.slope > 0 { 0 } else { self.length };
                let Some(ground) = draft.at(floor) else {
                    continue;
                };
                if self.slope != 0 && !is_lowest {
                    *ground = stairs;
                } else if !ground.is_opaque() {
                    // A bridge, where a cave goes under it.
                    *ground = Block::Planks;
                }
                let luck = luck_at(floor);
                if side == 0 && has_rails && !luck.is_multiple_of(4) {
                    draft.put_in_air(floor + up, rail);
                }
                if side != 0 && (luck >> 8).is_multiple_of(24) {
                    draft.put_in_air(floor + up * 3, Block::Cobweb);
                }
            }
            if self.slope == 0 && step % APART == 2 {
                for side in [across, -across] {
                    let post = floor + side + up;
                    draft.fill(post, post + up, Block::Fence);
                }
                let beam = floor + up * 3;
                draft.fill(beam - across, beam + across, Block::Planks);
                if luck_at(beam).is_multiple_of(7) {
                    let torch = Block::WallTorch.facing_to(self.along);
                    draft.put_in_air(beam + self.along, torch);
                }
            }
        }
        if let Some(chest) = self.chest() {
            draft.fill(chest, chest, Block::Chest);
        }
        if let Some(spawner) = self.spawner() {
            for i in 0..9 * 3 * 3 {
                let place = spawner + self.along * (i % 9 - 4) + across * (i / 9 % 3 - 1);
                let place = place + up * (i / 27);
                if luck_at(place).is_multiple_of(2) {
                    draft.put_in_air(place, Block::Cobweb);
                }
            }
            draft.fill(spawner, spawner, Block::Spawner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mines_are_common_and_whole() {
        let generator = Generator::new(42);
        let squares = (0..64).map(|i| IVec2::new(i % 8 - 4, i / 8 - 4) * SQUARE);
        let mines: Vec<Mineshaft> = squares
            .filter_map(|column| generator.mineshaft(column))
            .collect();
        println!("{} mines in 64 squares", mines.len());
        assert!((20..60).contains(&mines.len()), "{}", mines.len());
        let most = mines.iter().map(|mine| mine.passages.len()).max();
        assert_eq!(most, Some(MOST_PASSAGES));
        let block_at = |place: IVec3| {
            let (chunk, local) = world::split(place);
            let column = IVec2::new(chunk.x, chunk.z);
            assert!(generator.mineshaft(column).is_some(), "leaves its square");
            generator.column(column)[chunk.y as usize].get(local)
        };
        let mine = &mines[0];
        let chests: Vec<IVec3> = mine.chests().take(6).collect();
        let spawners: Vec<IVec3> = mine.spawners().take(4).collect();
        assert!(!chests.is_empty() && !spawners.is_empty());
        // One or two can be where another passage has something, or under a stronghold.
        let whole = |places: &[IVec3], block| {
            let there = places.iter().filter(|place| block_at(**place) == block);
            there.count() + 1 >= places.len()
        };
        assert!(whole(&chests, Block::Chest));
        assert!(whole(&spawners, Block::Spawner));
        for passage in mine.passages.iter().take(8) {
            for step in 0..passage.length {
                let floor = passage.floor(step);
                assert_ne!(block_at(floor), Block::Air, "can't walk there");
            }
        }
    }
}
