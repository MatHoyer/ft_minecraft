//! What slowly changes by itself: grass spreads, crops grow, farmland dries.

use glam::IVec3;
use world::{Block, World};

/// How far water reaches farmland.
const WATER_REACH: i32 = 4;
/// How far torches make crops grow.
const LAMP_REACH: i32 = 5;
/// How far torches melt snow.
const WARMTH_REACH: i32 = 2;

/// What a block picked at random becomes. `luck` is any number.
pub fn change(world: &World, position: IVec3, luck: u32) -> Option<(IVec3, Block)> {
    let block = world.block(position);
    if block.is_grass() {
        return grass(world, position, block, luck);
    }
    if block == Block::Fire {
        // Netherrack burns forever.
        let burns_out = world.block(position - IVec3::Y) != Block::Netherrack;
        return burns_out.then_some((position, Block::Air));
    }
    if block.layers() > 0 {
        return is_warm(world, position).then_some((position, Block::Air));
    }
    if block == Block::Ice {
        return is_warm(world, position).then_some((position, Block::Water));
    }
    if block.is_lava() {
        return lava(world, position, luck).map(|place| (place, Block::Fire));
    }
    if block == Block::SugarCane {
        let above = position + IVec3::Y;
        let is_tall = (1..3).all(|y| world.block(position - IVec3::Y * y) == block);
        let grows = luck.is_multiple_of(8) && !is_tall && world.block(above) == Block::Air;
        return grows.then_some((above, block));
    }
    if block.is_farmland() {
        let above = world.block(position + IVec3::Y);
        let wanted = match has_water(world, position) {
            _ if above.is_opaque() => Block::Dirt,
            true => Block::WetFarmland,
            false if above.is_crop() => Block::Farmland,
            // First it dries, then it is dirt again.
            false if block == Block::WetFarmland => Block::Farmland,
            false => Block::Dirt,
        };
        return (block != wanted).then_some((position, wanted));
    }
    if block.is_wart() {
        // Without any light.
        let grown = block.grown()?;
        return luck.is_multiple_of(10).then_some((position, grown));
    }
    if block.is_cocoa() {
        let grown = block.grown()?;
        return luck.is_multiple_of(5).then_some((position, grown));
    }
    if let Some(fruit) = block.fruit() {
        let sides = world::FACINGS.map(|side| position + side);
        let has_one = sides.iter().any(|side| world.block(*side) == fruit);
        let side = sides[(luck >> 5) as usize % 4];
        let ground = world.block(side - IVec3::Y);
        let has_room =
            world.block(side) == Block::Air && (ground.is_farmland() || ground.can_be_tilled());
        let grows = luck.is_multiple_of(8) && !has_one && has_room;
        return grows.then_some((side, fruit));
    }
    let grown = block.grown()?;
    let is_lit = is_lit(world, position);
    // 8 stages, whatever the number of images.
    let chance = growth(world, position) * block.stages() as f32 / 8.0;
    let is_time = (luck % 1000) as f32 / 1000.0 < chance;
    (is_lit && is_time).then_some((position, grown))
}

fn grass(world: &World, position: IVec3, grass: Block, luck: u32) -> Option<(IVec3, Block)> {
    let above = world.block(position + IVec3::Y);
    if above.is_opaque() {
        // Trees grow on grass.
        return (!above.is_log()).then_some((position, Block::Dirt));
    }
    let pick = |shift: u32, count: u32| (luck >> shift) as i32 % count as i32;
    let near = position + IVec3::new(pick(0, 3) - 1, pick(4, 5) - 3, pick(9, 3) - 1);
    let can_spread = world.block(near) == Block::Dirt
        && !world.block(near + IVec3::Y).is_opaque()
        && !world.block(near + IVec3::Y).is_liquid()
        && world.sees_sky(near);
    can_spread.then_some((near, grass))
}

/// Where lava lights a fire: up to 2 blocks above it, or on what burns next to
/// it. The rules of Minecraft.
fn lava(world: &World, position: IVec3, luck: u32) -> Option<IVec3> {
    // Digits in base 3.
    let pick = |index: u32| (luck / 3u32.pow(index) % 3) as i32;
    let aside = |step: i32| {
        let step = step as u32;
        IVec3::new(pick(2 * step + 1) - 1, 0, pick(2 * step + 2) - 1)
    };
    let is_free = |place: IVec3| world.block(place) == Block::Air;
    if pick(0) == 0 {
        return (0..3)
            .map(|step| position + aside(step))
            .find(|side| world.block(*side).burning() > 0 && is_free(*side + IVec3::Y))
            .map(|side| side + IVec3::Y);
    }
    let mut place = position;
    for step in 0..pick(0) {
        place += aside(step) + IVec3::Y;
        if !is_free(place) {
            return None;
        }
        if world::fuel_around(world, place) > 0 {
            return Some(place);
        }
    }
    None
}

fn has_water(world: &World, position: IVec3) -> bool {
    let side = 2 * WATER_REACH + 1;
    (0..side * side * 2)
        .map(|i| {
            IVec3::new(
                i % side - WATER_REACH,
                i / side / side,
                i / side % side - WATER_REACH,
            )
        })
        .any(|offset| world.block(position + offset).is_water())
}

/// Enough for what grows.
pub fn is_lit(world: &World, position: IVec3) -> bool {
    world.sees_sky(position) || has_lamp(world, position, LAMP_REACH)
}

/// Snow melts there.
pub fn is_warm(world: &World, position: IVec3) -> bool {
    has_lamp(world, position, WARMTH_REACH)
}

fn has_lamp(world: &World, position: IVec3, reach: i32) -> bool {
    let side = 2 * reach + 1;
    (0..side.pow(3))
        .map(|i| IVec3::new(i % side, i / side % side, i / side / side) - reach)
        .any(|offset| world.block(position + offset).light() > 0)
}

/// The chance of growing, better with wet farmland all around. The formula of
/// Minecraft.
fn growth(world: &World, position: IVec3) -> f32 {
    let ground = position - IVec3::Y;
    let mut points = 1.0;
    for i in 0..9 {
        let offset = IVec3::new(i % 3 - 1, 0, i / 3 - 1);
        let worth = match world.block(ground + offset) {
            Block::WetFarmland => 3.0,
            Block::Farmland => 1.0,
            _ => 0.0,
        };
        points += if offset == IVec3::ZERO {
            worth
        } else {
            worth / 4.0
        };
    }
    1.0 / ((25.0f32 / points).floor() + 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec2;
    use std::sync::Arc;
    use world::Chunk;

    fn field() -> World {
        let mut world = World::default();
        let mut column: world::Column =
            std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        column[0] = Arc::new(Chunk::filled(Block::Dirt));
        world.columns.insert(IVec2::ZERO, column);
        world
    }

    fn wait(world: &mut World, times: u32) {
        let mut luck = 7u32;
        for i in 0..times {
            luck = luck.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let position = IVec3::new(i as i32 % 32, 31 + i as i32 / 1024 % 2, i as i32 / 32 % 32);
            if let Some((position, block)) = change(world, position, luck >> 7) {
                assert!(world.set_block(position, block));
            }
        }
    }

    #[test]
    fn grass_spreads_in_the_light_and_dies_under_stone() {
        let mut world = field();
        let count = |world: &World| {
            let all = (0..1024).map(|i| world.block(IVec3::new(i % 32, 31, i / 32)));
            all.filter(|block| block.is_grass()).count()
        };
        wait(&mut world, 20_000);
        assert_eq!(count(&world), 0, "from nothing");
        world.set_block(IVec3::new(16, 31, 16), Block::Grass);
        wait(&mut world, 1_000_000);
        assert!(count(&world) > 900, "{}", count(&world));
        world.set_block(IVec3::new(16, 32, 16), Block::Stone);
        wait(&mut world, 10_000);
        assert_eq!(world.block(IVec3::new(16, 31, 16)), Block::Dirt);
    }

    #[test]
    fn lava_lights_what_burns_near_it() {
        let fires = |fuel: IVec3, block| {
            let mut world = field();
            let lava = IVec3::new(16, 31, 16);
            world.set_block(lava, Block::Lava);
            world.set_block(lava + fuel, block);
            let lit = (0..3u32.pow(7)).filter_map(|luck| change(&world, lava, luck));
            lit.map(|(place, block)| {
                assert_eq!((block, world.block(place)), (Block::Fire, Block::Air));
            })
            .count()
        };
        for near in [IVec3::X, IVec3::new(1, 2, 0), IVec3::new(2, 1, 0)] {
            assert!(fires(near, Block::Planks) > 0, "{near}");
            assert_eq!(fires(near, Block::Stone), 0);
        }
        assert_eq!(fires(IVec3::X * 4, Block::Planks), 0, "too far");
    }

    #[test]
    fn cocoa_grows_without_light() {
        let mut world = field();
        let pod = IVec3::new(5, 32, 5);
        world.set_block(pod - IVec3::X, Block::JungleLog);
        world.set_block(pod + IVec3::Y, Block::Stone);
        world.set_block(pod, Block::CocoaGreen.facing_to(IVec3::X));
        wait(&mut world, 2048 * 100);
        assert_eq!(world.block(pod), Block::CocoaRipe.facing_to(IVec3::X));
    }

    #[test]
    fn crops_need_light_and_like_water() {
        let mut world = field();
        for x in 1..30 {
            world.set_block(IVec3::new(x, 31, 5), Block::Farmland);
        }
        world.set_block(IVec3::new(6, 31, 6), Block::Water);
        for x in [6, 20] {
            world.set_block(IVec3::new(x, 32, 5), Block::WheatStage0);
        }
        // This one is in the dark.
        world.set_block(IVec3::new(7, 32, 5), Block::CarrotStage0);
        world.set_block(IVec3::new(7, 40, 5), Block::Stone);
        wait(&mut world, 2048 * 300);
        assert_eq!(world.block(IVec3::new(6, 31, 5)), Block::WetFarmland);
        assert_eq!(world.block(IVec3::new(20, 31, 5)), Block::Farmland);
        assert_eq!(world.block(IVec3::new(28, 31, 5)), Block::Dirt);
        assert_eq!(world.block(IVec3::new(6, 32, 5)), Block::WheatStage7);
        assert_eq!(world.block(IVec3::new(20, 32, 5)), Block::WheatStage7);
        assert_eq!(world.block(IVec3::new(7, 32, 5)), Block::CarrotStage0);
    }

    /// New land must stay as it is, or each visit would be saved.
    #[test]
    fn new_land_is_already_settled() {
        let generator = worldgen::Generator::new(42);
        let center = world::split(generator.spawn().floor().as_ivec3()).0;
        let mut world = World::default();
        for offset in world::columns_around(3) {
            let position = IVec2::new(center.x, center.z) + offset;
            world.columns.insert(position, generator.column(position));
        }
        let corner = IVec3::new(center.x, 0, center.z) * world::CHUNK_SIZE;
        let mut changes = 0;
        for i in 0..32 * 32 * 200 {
            let position = corner + IVec3::new(i % 32, i / 1024, i / 32 % 32);
            changes += change(&world, position, (i as u32 * 7919) >> 3).is_some() as u32;
        }
        assert!(changes < 20, "{changes}");
    }
}
