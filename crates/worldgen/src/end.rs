//! An island of pale stone in the void, with pillars around the way out.

use glam::IVec3;
use world::{Block, CHUNK_SIZE, Realm};

use crate::{
    features::Draft,
    noise::{hash, noise2, noise3},
};

/// Where we arrive: on the edge of the island.
pub const ARRIVAL: IVec3 = IVec3::new(Realm::End.center() + 80, 61, 0);
const RADIUS: f32 = 94.0;

/// Its lowest and highest blocks.
pub fn island(seed: u32, x: i32, z: i32) -> Option<(i32, i32)> {
    let (local_x, local_z) = (x - Realm::End.center(), z);
    let distance = ((local_x * local_x) as f32 + (local_z * local_z) as f32).sqrt();
    if distance > RADIUS * 1.2 {
        return None;
    }
    let (wide_x, wide_z) = (x as f64, z as f64);
    let radius = RADIUS + 10.0 * noise2(seed ^ 0x41, wide_x / 40.0, wide_z / 40.0);
    // 1 in the middle, 0 on the edge.
    let inside = 1.0 - (distance / radius).powi(2);
    if inside <= 0.0 {
        return None;
    }
    let hills = noise2(seed ^ 0x42, wide_x / 32.0, wide_z / 32.0);
    let top = 57.0 + 5.0 * inside.sqrt() + 1.6 * hills * inside.min(0.5) * 2.0;
    let rocks = noise3(seed ^ 0x43, wide_x / 13.0, 0.5, wide_z / 13.0);
    let bottom = top - 2.0 - inside * (32.0 + 9.0 * rocks);
    Some((bottom.round() as i32, top.round() as i32))
}

pub fn fill(seed: u32, draft: &mut Draft) {
    let (pillars, exit) = (pillars(seed), exit(seed));
    for i in 0..CHUNK_SIZE * CHUNK_SIZE {
        let (x, z) = (
            draft.origin.x + i % CHUNK_SIZE,
            draft.origin.y + i / CHUNK_SIZE,
        );
        if let Some((bottom, top)) = island(seed, x, z) {
            draft.fill(
                IVec3::new(x, bottom, z),
                IVec3::new(x, top, z),
                Block::EndStone,
            );
        }
        for (top, radius) in &pillars {
            let away = (x - top.x).pow(2) + (z - top.z).pow(2);
            if away <= radius * radius + 1 {
                draft.fill(
                    IVec3::new(x, 45, z),
                    IVec3::new(x, top.y, z),
                    Block::Obsidian,
                );
            }
        }
        let away = (x - exit.x).pow(2) + (z - exit.z).pow(2);
        if away <= 25 {
            draft.fill(
                IVec3::new(x, exit.y, z),
                IVec3::new(x, exit.y + 8, z),
                Block::Air,
            );
        }
        // A bowl, with a post in the middle.
        let height = match away {
            0 => 3,
            1..=5 => -1,
            6..=12 => 0,
            _ => continue,
        };
        draft.fill(
            IVec3::new(x, exit.y - 1, z),
            IVec3::new(x, exit.y + height, z),
            Block::Bedrock,
        );
    }
    for (top, _) in pillars {
        draft.fill(top, top, Block::Bedrock);
    }
}

/// The highest block in the middle of each one, and its radius.
pub fn pillars(seed: u32) -> [(IVec3, i32); 10] {
    const AWAY: f32 = 42.0;
    // Where the lowest one is.
    let first = hash(seed ^ 0x44, 0, 0, 0) as i32 & 0xff;
    std::array::from_fn(|i| {
        let turn = i as f32 * std::f32::consts::TAU / 10.0;
        // 3 and 10 have nothing in common: each height comes once.
        let rank = (i as i32 * 3 + first) % 10;
        let x = Realm::End.center() + (turn.cos() * AWAY) as i32;
        let top = IVec3::new(x, 73 + rank * 3, (turn.sin() * AWAY) as i32);
        (top, 2 + rank / 4)
    })
}

/// The middle of the way out, just above the ground.
pub fn exit(seed: u32) -> IVec3 {
    let x = Realm::End.center();
    let ground = island(seed, x, 0).map_or(0, |(_, top)| top);
    IVec3::new(x, ground + 1, 0)
}

/// What becomes a portal once the dragon is dead.
pub fn exit_portal(exit: IVec3) -> impl Iterator<Item = IVec3> {
    world::columns_around(2)
        .into_iter()
        .filter(|side| (1..=5).contains(&side.length_squared()))
        .map(move |side| exit + IVec3::new(side.x, 0, side.y))
}
