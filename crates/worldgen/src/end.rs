//! An island of pale stone in the void, with pillars around the way out. Far
//! from it, many others.

use glam::{IVec2, IVec3};
use world::{Block, CHUNK_SIZE, Realm};

use crate::{
    features::{Draft, Random},
    noise::{hash, noise2, noise3},
};

/// Where we arrive: on the edge of the island.
pub const ARRIVAL: IVec3 = IVec3::new(Realm::End.center() + 80, 61, 0);
const RADIUS: f32 = 94.0;
/// Nothing between the first island and this distance.
pub const OUTER: f32 = 900.0;
/// Each dragon opens one more way to the outer islands, up to this.
pub const GATEWAYS: u8 = 20;

/// Its lowest and highest blocks.
pub fn island(seed: u32, x: i32, z: i32) -> Option<(i32, i32)> {
    let (local_x, local_z) = (x - Realm::End.center(), z);
    let distance = (local_x as f32).hypot(local_z as f32);
    if distance > OUTER {
        return outer_island(seed, x, z);
    }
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

fn outer_island(seed: u32, x: i32, z: i32) -> Option<(i32, i32)> {
    let noise = |salt: u32, size: f64| noise2(seed ^ salt, x as f64 / size, z as f64 / size);
    let inside = (noise(0x45, 90.0) + 0.25 * noise(0x46, 24.0) - 0.22) * 1.6;
    if inside <= 0.0 {
        return None;
    }
    let top = 54.0 + 9.0 * inside.min(1.0).sqrt() + 1.5 * noise(0x47, 30.0) * inside.min(1.0);
    let bottom = top - 1.0 - inside.min(1.0) * (30.0 + 9.0 * noise(0x48, 11.0));
    Some((bottom.round() as i32, top.round() as i32))
}

/// Above the edge of the first island. `number` counts the dragons, from 0.
pub fn gateway(number: u8) -> IVec3 {
    // 7 and 20 have nothing in common: each side comes once.
    let turn = (number as i32 * 7 + 3) % GATEWAYS as i32;
    let (sin, cos) = (turn as f32 * std::f32::consts::TAU / GATEWAYS as f32).sin_cos();
    let away = |part: f32| (part * 96.0) as i32;
    IVec3::new(Realm::End.center() + away(cos), 75, away(sin))
}

/// Where that gateway leads: a place to stand, and the way back beside it.
pub fn landing(seed: u32, number: u8) -> (IVec3, IVec3) {
    let line = (gateway(number) - IVec3::X * Realm::End.center())
        .as_vec3()
        .with_y(0.0);
    let line = line.normalize();
    let flat = (0..2000).find_map(|i| {
        let place = (line * (1024.0 + i as f32 * 4.0)).as_ivec3();
        let place = place + IVec3::X * Realm::End.center();
        let (_, top) = island(seed, place.x, place.z)?;
        let (_, beside) = island(seed, place.x + 3, place.z)?;
        (top > 58 && top == beside).then_some(place.with_y(top + 1))
    });
    let place = flat.unwrap_or(ARRIVAL);
    (place, place + IVec3::X * 3)
}

fn add_chorus(seed: u32, draft: &mut Draft, column: IVec2) {
    let mut random = Random::new(seed ^ 0x49, column.x, 0, column.y);
    for _ in 0..random.range(0, 5) {
        let x = column.x * CHUNK_SIZE + random.range(0, CHUNK_SIZE - 1);
        let z = column.y * CHUNK_SIZE + random.range(0, CHUNK_SIZE - 1);
        let is_far = ((x - Realm::End.center()) as f32).hypot(z as f32) > OUTER;
        let luck = random.range(0, i32::MAX - 1) as u32;
        if let Some((_, top)) = island(seed, x, z).filter(|_| is_far) {
            for (place, block) in chorus(IVec3::new(x, top + 1, z), luck) {
                draft.put_in_air(place, block);
            }
        }
    }
}

/// A plant that splits as it goes up, from its lowest stem.
pub fn chorus(base: IVec3, luck: u32) -> Vec<(IVec3, Block)> {
    const MOST_SPLITS: i32 = 4;
    let mut random = Random::new(luck, base.x, base.y, base.z);
    let mut stems = vec![base];
    let mut flowers = Vec::new();
    let mut tips = vec![(base, 0)];
    while let Some((start, splits)) = tips.pop() {
        let mut tip = start;
        for _ in 0..random.range(1, 3) + (splits == 0) as i32 {
            tip.y += 1;
            stems.push(tip);
        }
        let mut has_split = false;
        if splits < MOST_SPLITS {
            for _ in 0..random.range(0, 3) + (splits == 0) as i32 {
                let side = world::FACINGS[random.range(0, 3) as usize];
                let beside = tip + side;
                // Two stems side by side would look like one.
                let is_free = |place: IVec3| {
                    world::FACINGS
                        .iter()
                        .map(|side| place + side)
                        .chain([place])
                        .all(|near| near == tip || !stems.contains(&near))
                };
                if is_free(beside)
                    && is_free(beside + IVec3::Y)
                    && !stems.contains(&(beside - IVec3::Y))
                {
                    stems.push(beside);
                    tips.push((beside, splits + 1));
                    has_split = true;
                }
            }
        }
        if !has_split {
            flowers.push(tip + IVec3::Y);
        }
    }
    // Other stems may have come there since.
    flowers.retain(|flower| !stems.contains(flower));
    let stems = stems.into_iter().map(|place| (place, Block::ChorusPlant));
    let flowers = flowers
        .into_iter()
        .map(|place| (place, Block::ChorusFlower));
    stems.chain(flowers).collect()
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
    let here = draft.origin / CHUNK_SIZE;
    for side in world::columns_around(1) {
        add_chorus(seed, draft, here + side);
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
