//! Beacons: what they need under them, and what they do.

use glam::IVec3;

use crate::{Block, Effect, World};

/// What can be chosen, and the levels it takes.
pub const BEACON_EFFECTS: [(Effect, u8); 6] = [
    (Effect::Speed, 1),
    (Effect::Haste, 1),
    (Effect::Resistance, 2),
    (Effect::JumpBoost, 2),
    (Effect::Strength, 3),
    (Effect::Regeneration, 4),
];

/// Any of these, one each time.
pub const BEACON_PRICES: [Block; 4] = [
    Block::IronIngot,
    Block::GoldIngot,
    Block::Diamond,
    Block::Emerald,
];

/// How many whole squares of metal or diamond there are under it, each larger
/// than the one above: up to 4. 0 when something hides the sky.
pub fn beacon_level(world: &World, beacon: IVec3) -> u8 {
    if world.block(beacon) != Block::Beacon || !world.sees_sky(beacon) {
        return 0;
    }
    let is_whole = |level: &i32| {
        let across = -level..=*level;
        across.clone().all(|x| {
            across.clone().all(|z| {
                let block = world.block(beacon + IVec3::new(x, -level, z));
                matches!(
                    block,
                    Block::IronBlock | Block::GoldBlock | Block::DiamondBlock | Block::EmeraldBlock
                )
            })
        })
    };
    (1..=4).take_while(is_whole).count() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chunk, Column};
    use glam::IVec2;
    use std::sync::Arc;

    #[test]
    fn beacons_need_whole_squares_and_the_sky() {
        let mut world = World::default();
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        let beacon = IVec3::new(15, 40, 15);
        world.set_block(beacon, Block::Beacon);
        assert_eq!(beacon_level(&world, beacon), 0);
        for level in 1..=4 {
            for i in 0..(2 * level + 1) * (2 * level + 1) {
                let side = 2 * level + 1;
                let place = IVec3::new(i % side - level, -level, i / side - level);
                world.set_block(beacon + place, Block::GoldBlock);
            }
            assert_eq!(beacon_level(&world, beacon), level as u8);
        }
        world.set_block(beacon + IVec3::new(3, -3, 3), Block::Stone);
        assert_eq!(beacon_level(&world, beacon), 2);
        world.set_block(beacon + IVec3::Y * 20, Block::Stone);
        assert_eq!(beacon_level(&world, beacon), 0);
    }
}
