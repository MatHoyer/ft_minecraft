//! An island of pale stone, in the void.

use glam::IVec3;
use world::{Block, CHUNK_SIZE, Realm};

use crate::{
    features::Draft,
    noise::{noise2, noise3},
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
    }
}
