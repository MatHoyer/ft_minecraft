//! Houses and fields along two roads that cross at a well.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, SEA_LEVEL};

use crate::{
    Biome, Generator,
    features::{Draft, Random},
};

/// There is at most one in each square of this many columns.
const SQUARE: i32 = 24;
/// From the well to the end of the roads.
const ROAD: i32 = 38;
/// From the middle of a house to its walls.
const HALF: i32 = 3;
pub const JOBS: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lot {
    Field,
    /// The job of who lives there.
    House(u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// The middle, on the floor.
    middle: IVec3,
    /// Toward the road.
    front: IVec3,
    lot: Lot,
}

impl Place {
    /// In front of the door, and the job of who lives there.
    pub fn villager(&self) -> Option<(IVec3, u8)> {
        match self.lot {
            Lot::Field => None,
            Lot::House(job) => Some((self.middle + self.front * (HALF + 1) + IVec3::Y, job)),
        }
    }
}

pub struct Village {
    /// The middle of the well, on the ground.
    pub center: IVec3,
    pub places: Vec<Place>,
    is_sandy: bool,
}

impl Village {
    /// The only one that can cross this column.
    pub fn near(generator: &Generator, column: IVec2) -> Option<Self> {
        let square = column.div_euclid(IVec2::splat(SQUARE));
        let mut random = Random::new(generator.seed ^ 0x51, square.x, 0, square.y);
        let size = SQUARE * CHUNK_SIZE;
        // All of it stays in its square.
        let margin = ROAD + 8;
        let mut along = |square: i32| square * size + random.range(margin, size - 1 - margin);
        let (x, z) = (along(square.x), along(square.y));
        let surface = generator.surface(x, z);
        let is_sandy = surface.biome == Biome::Desert;
        let is_nice = is_sandy || matches!(surface.biome, Biome::Plains | Biome::Savanna);
        if !is_nice || surface.ground <= SEA_LEVEL + 1 {
            return None;
        }
        let center = IVec3::new(x, surface.ground, z);
        let mut places = Vec::new();
        for (along, front) in [(IVec3::X, IVec3::Z), (IVec3::Z, IVec3::X)] {
            for far in [-34, -23, -12, 12, 23, 34] {
                for side in [-1, 1] {
                    let (is_used, luck) = (random.range(0, 9) < 7, random.range(0, 99));
                    // The two roads would share these corners.
                    if !is_used || along == IVec3::Z && i32::abs(far) == 12 {
                        continue;
                    }
                    let front = front * -side;
                    let middle = center + along * far - front * 7;
                    let door = middle + front * (HALF + 1);
                    let floor = generator.surface(door.x, door.z).ground;
                    let behind = generator.surface(middle.x, middle.z).ground;
                    if floor <= SEA_LEVEL || (floor - behind).abs() > 4 {
                        continue;
                    }
                    places.push(Place {
                        middle: middle.with_y(floor),
                        front,
                        lot: match luck {
                            0..30 => Lot::Field,
                            _ => Lot::House((luck % JOBS as i32) as u8),
                        },
                    });
                }
            }
        }
        // Too steep around here for people to stay.
        (places.len() >= 5).then_some(Self {
            center,
            places,
            is_sandy,
        })
    }

    pub fn draw(&self, generator: &Generator, draft: &mut Draft) {
        let corner = draft.origin + CHUNK_SIZE / 2;
        let away = (corner - IVec2::new(self.center.x, self.center.z)).abs();
        if away.max_element() > ROAD + 8 + CHUNK_SIZE / 2 {
            return;
        }
        for i in 0..CHUNK_SIZE * CHUNK_SIZE {
            let (x, z) = (
                draft.origin.x + i % CHUNK_SIZE,
                draft.origin.y + i / CHUNK_SIZE,
            );
            let (away_x, away_z) = ((x - self.center.x).abs(), (z - self.center.z).abs());
            if away_x.min(away_z) > 1 || away_x.max(away_z) > ROAD {
                continue;
            }
            self.pave(generator, draft, x, z);
        }
        for place in &self.places {
            for step in HALF + 1..6 {
                let path = place.middle + place.front * step;
                self.pave(generator, draft, path.x, path.z);
            }
            match place.lot {
                Lot::Field => self.draw_field(draft, place),
                Lot::House(job) => self.draw_house(draft, place, job),
            }
        }
        self.draw_well(draft);
    }

    fn pave(&self, generator: &Generator, draft: &mut Draft, x: i32, z: i32) {
        let ground = generator.surface(x, z).ground;
        if ground > SEA_LEVEL {
            let road = IVec3::new(x, ground, z);
            draft.fill(road, road, Block::Gravel);
            // Under it nothing holds gravel above a cave.
            draft.fill(road - IVec3::Y, road - IVec3::Y, Block::Dirt);
            draft.fill(road + IVec3::Y, road + IVec3::Y * 3, Block::Air);
        }
    }

    /// Something flat to build on, without trees.
    fn level(&self, draft: &mut Draft, middle: IVec3, half: i32, block: Block) {
        let side = IVec3::new(half, 0, half);
        draft.fill(
            middle - side + IVec3::Y,
            middle + side + IVec3::Y * 9,
            Block::Air,
        );
        for i in 0..(2 * half + 1).pow(2) {
            let offset = IVec3::new(i % (2 * half + 1), 0, i / (2 * half + 1)) - side;
            draft.fill_down(middle + offset - IVec3::Y, Block::Dirt);
        }
        draft.fill(middle - side, middle + side, block);
    }

    fn draw_house(&self, draft: &mut Draft, place: &Place, job: u8) {
        let up = IVec3::Y;
        let (middle, front) = (place.middle, place.front);
        let along = IVec3::new(front.z, 0, front.x).abs();
        let (base, wall, post, roof) = if self.is_sandy {
            let sand = Block::Sandstone;
            (sand, sand, sand, sand)
        } else {
            use Block::*;
            (Cobblestone, Planks, OakLog, Cobblestone)
        };
        self.level(draft, middle, HALF, Block::Planks);
        let side = IVec3::new(HALF, 0, HALF);
        let inside = side - IVec3::new(1, 0, 1);
        draft.fill(middle - side + up, middle + side + up * 3, wall);
        draft.fill(middle - side + up, middle + side + up, base);
        for (x, z) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let post_at = middle + IVec3::new(x, 0, z) * HALF;
            draft.fill(post_at, post_at + up * 3, post);
        }
        for step in 0..4 {
            let side = IVec3::new(1, 0, 1) * (HALF + 1 - step);
            let layer = middle + up * (4 + step);
            draft.fill(layer - side, layer + side, roof);
        }
        draft.fill(middle - inside + up, middle + inside + up * 3, Block::Air);
        let mut put = |position: IVec3, block: Block| draft.fill(position, position, block);
        for window in [along, -along, -front] {
            put(middle + window * HALF + up * 2, Block::GlassPane);
        }
        let door = middle + front * HALF + up;
        put(door, Block::ClosedDoor.facing_to(front));
        put(door + up, Block::ClosedDoorTop);
        // The back is where things are.
        let back = middle - front * (HALF - 1) + up;
        let tool = match job {
            1 => Block::Furnace.facing_to(front),
            2 => Block::LitFurnace.facing_to(front),
            _ => Block::CraftingTable,
        };
        put(back, tool);
        put(back + along, Block::Chest.facing_to(front));
        put(back + along * 2, Block::Torch);
        let foot = middle - along * 2;
        put(foot + up, Block::BedFoot.facing_to(-front));
        put(foot - front + up, Block::BedHead.facing_to(-front));
    }

    fn draw_field(&self, draft: &mut Draft, place: &Place) {
        let middle = place.middle;
        self.level(draft, middle, HALF + 1, Block::OakLog);
        let mut random = Random::new(0x52, middle.x, 0, middle.z);
        let is_wheat = random.range(0, 2) > 0;
        for i in 0..(2 * HALF + 1).pow(2) {
            let (x, z) = (i % (2 * HALF + 1) - HALF, i / (2 * HALF + 1) - HALF);
            let soil = middle + IVec3::new(x, 0, z);
            if x == 0 {
                draft.fill(soil, soil, Block::Water);
                continue;
            }
            let (first, last) = if is_wheat {
                (Block::WheatStage0, Block::WheatStage7)
            } else {
                (Block::CarrotStage0, Block::CarrotStage3)
            };
            let crop = Block::ALL[random.range(first as i32, last as i32) as usize];
            draft.fill(soil, soil, Block::WetFarmland);
            draft.fill(soil + IVec3::Y, soil + IVec3::Y, crop);
        }
    }

    fn draw_well(&self, draft: &mut Draft) {
        let up = IVec3::Y;
        let stone = if self.is_sandy {
            Block::Sandstone
        } else {
            Block::Cobblestone
        };
        self.level(draft, self.center, 2, stone);
        let side = |wide: i32| IVec3::new(wide, 0, wide);
        let center = self.center;
        draft.fill(center - side(2) - up * 4, center + side(2) + up, stone);
        draft.fill(center - side(1) + up, center + side(1) + up, Block::Air);
        draft.fill(center - side(1) - up * 3, center + side(1), Block::Water);
        draft.fill(center - side(2) + up * 4, center + side(2) + up * 4, stone);
        for (x, z) in [(-2, -2), (-2, 2), (2, -2), (2, 2)] {
            let post = center + IVec3::new(x, 2, z);
            draft.fill(post, post + up, Block::OakLog);
        }
    }
}
