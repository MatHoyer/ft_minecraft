//! Small rooms that caves open into, with a monster spawner and chests.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, SEA_LEVEL};

use crate::{
    Generator,
    features::{Draft, Random},
    noise::hash,
};

/// Places looked at in each column. Most of them are not beside a cave.
const TRIES: i32 = 10;
const LOWEST: i32 = 14;
const HIGHEST: i32 = 48;
/// Inside.
const HEIGHT: i32 = 3;
/// How many blocks of its walls a cave opens. More would be a hall.
const OPENINGS: std::ops::RangeInclusive<usize> = 1..=6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dungeon {
    /// The middle of its floor.
    pub center: IVec3,
    /// From there to its walls, along x and z.
    pub half: IVec2,
    /// Any number: which monsters live there.
    pub luck: u32,
}

impl Dungeon {
    /// The one in this column, if there is one. All of it is inside.
    pub(crate) fn find(generator: &Generator, column: IVec2) -> Option<Self> {
        let mut random = Random::new(generator.seed ^ 0xd6, column.x, 0, column.y);
        let origin = column * CHUNK_SIZE;
        (0..TRIES).find_map(|_| {
            let half = IVec2::new(random.range(3, 4), random.range(3, 4));
            let mut along = |origin: i32| origin + random.range(6, CHUNK_SIZE - 7);
            let (x, z) = (along(origin.x), along(origin.y));
            let center = IVec3::new(x, random.range(LOWEST, HIGHEST), z);
            let dungeon = Self {
                center,
                half,
                luck: hash(generator.seed ^ 0xd7, x, center.y, z),
            };
            // Under dry land, with enough rock above.
            let ground = generator.surface(x, z).ground;
            let is_deep = ground > SEA_LEVEL + 2 && center.y + HEIGHT + 8 < ground;
            let is_open = |place: &IVec3| {
                let ground = generator.surface(place.x, place.z).ground;
                generator.is_cave(place.x, place.y, place.z, ground)
            };
            let is_good = is_deep && {
                let doors = dungeon.walls().filter(|place| place.y == center.y + 1);
                OPENINGS.contains(&doors.filter(is_open).count())
            };
            is_good.then_some(dungeon)
        })
    }

    pub fn spawner(&self) -> IVec3 {
        self.center + IVec3::Y
    }

    /// Against two walls.
    pub fn chests(&self) -> [IVec3; 2] {
        let side = 1 - (self.luck >> 8 & 1) as i32 * 2;
        [
            self.center + IVec3::new(self.half.x, 1, side),
            self.center + IVec3::new(-side, 1, -self.half.y),
        ]
    }

    fn walls(&self) -> impl Iterator<Item = IVec3> {
        let (center, half) = (self.center, self.half + 1);
        (1..=HEIGHT)
            .flat_map(move |y| (-half.x..=half.x).map(move |x| (x, y)))
            .flat_map(move |(x, y)| (-half.y..=half.y).map(move |z| IVec3::new(x, y, z)))
            .filter(move |side| side.x.abs() == half.x || side.z.abs() == half.y)
            .map(move |side| center + side)
    }

    pub(crate) fn draw(&self, seed: u32, draft: &mut Draft) {
        let old = |place: IVec3| {
            let luck = hash(seed ^ 0xd8, place.x, place.y, place.z);
            match luck % 4 {
                0 => Block::Cobblestone,
                _ => Block::MossyCobblestone,
            }
        };
        for wall in self.walls() {
            // Where the cave comes in.
            if let Some(place) = draft.at(wall)
                && *place != Block::Air
            {
                *place = Block::Cobblestone;
            }
        }
        let side = IVec3::new(self.half.x, 0, self.half.y);
        for x in -side.x - 1..=side.x + 1 {
            for z in -side.z - 1..=side.z + 1 {
                let floor = self.center + IVec3::new(x, 0, z);
                draft.fill(floor, floor, old(floor));
            }
        }
        let up = IVec3::Y;
        let (low, high) = (self.center - side + up, self.center + side + up * HEIGHT);
        draft.fill(low, high, Block::Air);
        draft.fill(self.spawner(), self.spawner(), Block::Spawner);
        for chest in self.chests() {
            draft.fill(chest, chest, Block::Chest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dungeons_are_rare_whole_and_open() {
        let generator = Generator::new(42);
        let all: Vec<(IVec2, Dungeon)> = (0..900)
            .map(|i| IVec2::new(i % 30 - 15, i / 30 - 15))
            .filter_map(|column| Some((column, generator.dungeon(column)?)))
            .collect();
        println!("{} dungeons in 900 columns", all.len());
        assert!((40..400).contains(&all.len()), "{}", all.len());
        let mut whole = 0;
        for (column, dungeon) in all.iter().take(12) {
            let blocks = generator.column(*column);
            let block_at = |place: IVec3| {
                let (chunk, local) = world::split(place);
                assert_eq!(IVec2::new(chunk.x, chunk.z), *column, "crosses a border");
                blocks[chunk.y as usize].get(local)
            };
            let is_whole = block_at(dungeon.spawner()) == Block::Spawner
                && dungeon
                    .chests()
                    .iter()
                    .all(|chest| block_at(*chest) == Block::Chest);
            let doors = dungeon
                .walls()
                .filter(|wall| wall.y == dungeon.center.y + 1);
            let is_open = doors.filter(|wall| block_at(*wall) == Block::Air).count() > 0;
            whole += (is_whole && is_open) as i32;
        }
        // The others are under a stronghold.
        assert!(whole >= 11, "{whole}");
    }
}
