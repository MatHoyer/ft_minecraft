//! Caverns over a sea of lava, and fortresses.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE};

use crate::{
    features::{Draft, Random},
    noise::{hash, noise2, noise3},
};

/// The highest block, which cannot be broken.
const CEILING: i32 = 127;
const LAVA_LEVEL: i32 = 31;
/// Noise is only known at each corner of a grid, and mixed in between: it is
/// slow, and changes slowly.
const GRID: i32 = 4;

/// Above 0 is rock.
fn density(seed: u32, x: i32, y: i32, z: i32) -> f32 {
    let noise = |salt: u32, wide: f64, high: f64| {
        let (x, y, z) = (x as f64 / wide, y as f64 / high + 0.5, z as f64 / wide);
        noise3(seed ^ salt, x, y, z)
    };
    let to_floor = (30 - y).max(0) as f32 / 30.0;
    let to_ceiling = (y - 98).max(0) as f32 / 29.0;
    noise(0x21, 74.0, 36.0) + 0.45 * noise(0x22, 27.0, 17.0) + to_floor * 0.6 + to_ceiling * 1.4
        - 0.04
}

pub fn fill(seed: u32, draft: &mut Draft) {
    let origin = draft.origin;
    const WIDE: i32 = CHUNK_SIZE / GRID + 1;
    const HIGH: i32 = (CEILING + 1) / GRID + 1;
    let corners: Vec<f32> = (0..WIDE * WIDE * HIGH)
        .map(|i| {
            let (x, z) = (i % WIDE * GRID, i / WIDE % WIDE * GRID);
            density(seed, origin.x + x, i / WIDE / WIDE * GRID, origin.y + z)
        })
        .collect();
    let density_at = |local: IVec3| {
        let cell = local / GRID;
        let part = (local % GRID).as_vec3() / GRID as f32;
        let corner = |x: i32, y: i32, z: i32| {
            let place = cell + IVec3::new(x, y, z);
            corners[((place.y * WIDE + place.z) * WIDE + place.x) as usize]
        };
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let edge = |y, z| mix(corner(0, y, z), corner(1, y, z), part.x);
        let side = |y| mix(edge(y, 0), edge(y, 1), part.z);
        mix(side(0), side(1), part.y)
    };
    for i in 0..CHUNK_SIZE * CHUNK_SIZE {
        let (local_x, local_z) = (i % CHUNK_SIZE, i / CHUNK_SIZE);
        let (x, z) = (origin.x + local_x, origin.y + local_z);
        let is_sandy = noise2(seed ^ 0x23, x as f64 / 38.0, z as f64 / 38.0) > 0.25;
        // How much rock there is right above.
        let mut depth = 0;
        for y in (0..=CEILING).rev() {
            let is_rock = density_at(IVec3::new(local_x, y, local_z)) > 0.0;
            depth = if is_rock { depth + 1 } else { 0 };
            let block = match (y, is_rock) {
                (0 | CEILING, _) => Block::Bedrock,
                (_, true) if depth < 4 && is_sandy && y < 70 => Block::SoulSand,
                (_, true) => Block::Netherrack,
                (..=LAVA_LEVEL, false) => Block::Lava,
                _ => continue,
            };
            if let Some(place) = draft.at(IVec3::new(x, y, z)) {
                *place = block;
            }
        }
    }
    decorate(seed, draft);
    crate::features::add_quartz(seed, draft);
}

/// Glowstone hangs from the ceiling, and fires burn here and there. Everything
/// stays far enough from the borders of the column.
fn decorate(seed: u32, draft: &mut Draft) {
    const MARGIN: i32 = 4;
    let origin = draft.origin;
    let mut random = Random::new(seed ^ 0x24, origin.x, 0, origin.y);
    let place = |random: &mut Random| {
        let x = origin.x + random.range(MARGIN, CHUNK_SIZE - 1 - MARGIN);
        let z = origin.y + random.range(MARGIN, CHUNK_SIZE - 1 - MARGIN);
        IVec3::new(x, random.range(LAVA_LEVEL + 2, CEILING - 6), z)
    };
    for _ in 0..14 {
        let start = place(&mut random);
        let is_air = |draft: &mut Draft, at: IVec3| draft.at(at).is_some_and(|b| *b == Block::Air);
        // Up to the ceiling.
        let Some(top) = (0..40)
            .map(|y| start + IVec3::Y * y)
            .find(|at| is_air(draft, *at) && !is_air(draft, at + IVec3::Y))
        else {
            continue;
        };
        for _ in 0..random.range(12, 40) {
            let offset = IVec3::new(
                random.range(-2, 2),
                -random.range(0, 3),
                random.range(-2, 2),
            );
            let hangs = draft
                .at(top + offset + IVec3::Y)
                .is_some_and(|above| above.is_opaque());
            if hangs {
                draft.put_in_air(top + offset, Block::Glowstone);
            }
        }
    }
    for _ in 0..10 {
        let start = place(&mut random);
        for y in 0..30 {
            let at = start - IVec3::Y * y;
            if draft
                .at(at)
                .is_some_and(|below| *below == Block::Netherrack)
            {
                draft.put_in_air(at + IVec3::Y, Block::Fire);
                break;
            }
        }
    }
}

/// Bridges of dark bricks that cross each other. There is one in each square of
/// this many columns.
const SQUARE: i32 = 11;
/// From the middle to each end.
const ARM: i32 = 96;
const FLOOR: i32 = 62;

pub struct Fortress {
    /// The middle, at the height of the floor.
    pub center: IVec3,
}

impl Fortress {
    /// The only one that can cross this column.
    pub fn near(seed: u32, column: IVec2) -> Self {
        let square = column.div_euclid(IVec2::splat(SQUARE));
        let mut random = Random::new(seed ^ 0x25, square.x, 0, square.y);
        let size = SQUARE * CHUNK_SIZE;
        // All of it stays in its square.
        let margin = ARM + 12;
        let mut along = |square: i32| square * size + random.range(margin, size - 1 - margin);
        Self {
            center: IVec3::new(along(square.x), FLOOR, along(square.y)),
        }
    }

    /// Where blazes come from: at the end of two bridges.
    pub fn spawners(&self) -> [IVec3; 2] {
        [IVec3::X, IVec3::Z].map(|along| self.center + along * ARM + IVec3::Y * 2)
    }

    /// At the end of the two others.
    pub fn chests(&self) -> [IVec3; 2] {
        [IVec3::NEG_X, IVec3::NEG_Z].map(|along| self.center + along * (ARM + 3) + IVec3::Y)
    }

    pub fn draw(&self, draft: &mut Draft) {
        const BRICK: Block = Block::NetherBrick;
        for along in [IVec3::X, IVec3::Z] {
            let across = IVec3::new(along.z, 0, along.x);
            let at = |far: i32, side: i32, up: i32| {
                self.center + along * far + across * side + IVec3::Y * up
            };
            draft.fill(at(-ARM, -2, 1), at(ARM, 2, 5), Block::Air);
            draft.fill(at(-ARM, -2, -1), at(ARM, 2, 0), BRICK);
            for side in [-2, 2] {
                draft.fill(at(-ARM, side, 1), at(ARM, side, 1), Block::NetherBrickFence);
            }
            for far in (-ARM..=ARM).step_by(12) {
                draft.fill(at(far, -2, 2), at(far, -2, 2), BRICK);
                draft.fill(at(far, 2, 2), at(far, 2, 2), BRICK);
                for i in 0..9 {
                    draft.fill_down(at(far + i % 3 - 1, i / 3 - 1, -2), BRICK);
                }
            }
        }
        let around = |center: IVec3, wide: i32, low: i32, high: i32| {
            let side = IVec3::new(wide, 0, wide);
            (
                center - side + IVec3::Y * low,
                center + side + IVec3::Y * high,
            )
        };
        // A hall in the middle, open on four sides.
        let mut room = |center: IVec3, wide: i32, high: i32, has_roof: bool| {
            let (low, top) = around(center, wide, 0, if has_roof { high } else { 1 });
            draft.fill(low, top, BRICK);
            let (low, top) = around(center, wide - 1, 1, if has_roof { high - 1 } else { 6 });
            draft.fill(low, top, Block::Air);
        };
        room(self.center, 7, 8, true);
        for spawner in self.spawners() {
            room(spawner - IVec3::Y * 2, 4, 1, false);
        }
        for chest in self.chests() {
            room(chest - IVec3::Y, 4, 5, true);
        }
        for along in [IVec3::X, IVec3::Z] {
            let across = IVec3::new(along.z, 0, along.x);
            // Doors, through all walls on the way.
            for (from, to) in [(-ARM + 2, -ARM + 9), (-8, 8), (ARM - 9, ARM - 2)] {
                draft.fill(
                    self.center + along * from - across + IVec3::Y,
                    self.center + along * to + across + IVec3::Y * 3,
                    Block::Air,
                );
            }
        }
        // What potions start with, in two corners of the hall.
        for i in 0..32 {
            let corner = if i < 16 { 3 } else { -6 };
            let bed = self.center + IVec3::new(corner + i % 4, 0, corner + i / 4 % 4);
            draft.fill(bed, bed, Block::SoulSand);
            let wart = [
                Block::NetherWartStage0,
                Block::NetherWartStage1,
                Block::NetherWartStage2,
            ][hash(7, bed.x, 0, bed.z) as usize % 3];
            draft.fill(bed + IVec3::Y, bed + IVec3::Y, wart);
        }
        for spawner in self.spawners() {
            draft.fill(spawner - IVec3::Y, spawner - IVec3::Y, BRICK);
            draft.fill(spawner, spawner, Block::Spawner);
        }
        for chest in self.chests() {
            draft.fill(chest, chest, Block::Chest);
        }
    }
}
