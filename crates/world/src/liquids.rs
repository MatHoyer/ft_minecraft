//! Water and lava: how high they are, and where they flow.

use glam::{DVec3, IVec3};

use crate::{Block, World};

const SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
/// What is around a source has one less, and so on down to 1.
const WATER: [Block; 7] = {
    use Block::*;
    [
        WaterFlow1, WaterFlow2, WaterFlow3, WaterFlow4, WaterFlow5, WaterFlow6, WaterFlow7,
    ]
};
const LAVA: [Block; 3] = [Block::LavaFlow1, Block::LavaFlow2, Block::LavaFlow3];

#[derive(Clone, Copy, PartialEq)]
enum Liquid {
    Water,
    Lava,
}

impl Liquid {
    fn flows(self) -> &'static [Block] {
        match self {
            Self::Water => &WATER,
            Self::Lava => &LAVA,
        }
    }

    fn source(self) -> Block {
        match self {
            Self::Water => Block::Water,
            Self::Lava => Block::Lava,
        }
    }

    fn fall(self) -> Block {
        match self {
            Self::Water => Block::WaterFall,
            Self::Lava => Block::LavaFall,
        }
    }

    /// 0 if it is something else.
    fn strength(self, block: Block) -> usize {
        if block == self.source() || block == self.fall() {
            self.flows().len() + 1
        } else {
            let place = self.flows().iter().position(|flow| *flow == block);
            place.map_or(0, |place| place + 1)
        }
    }
}

impl Block {
    fn liquid(self) -> Option<Liquid> {
        [Liquid::Water, Liquid::Lava]
            .into_iter()
            .find(|liquid| liquid.strength(self) > 0)
    }

    pub fn is_water(self) -> bool {
        self == Self::Water || Liquid::Water.strength(self) > 0
    }

    pub fn is_lava(self) -> bool {
        Liquid::Lava.strength(self) > 0
    }

    pub fn is_liquid(self) -> bool {
        self.liquid().is_some()
    }

    pub fn is_same_liquid(self, other: Self) -> bool {
        self.liquid() == other.liquid() && self.is_liquid()
    }

    /// A bucket can take it.
    pub fn is_source(self) -> bool {
        matches!(self, Self::Water | Self::Lava)
    }

    /// Share of the block that is full, with nothing above. 0 for the rest.
    pub fn fullness(self) -> f32 {
        self.liquid().map_or(0.0, |liquid| {
            liquid.strength(self) as f32 / (liquid.flows().len() + 1) as f32 * 0.88
        })
    }

    /// Falls when nothing holds it.
    pub fn is_loose(self) -> bool {
        matches!(
            self,
            Self::Sand | Self::RedSand | Self::Gravel | Self::DragonEgg
        ) || self.is_anvil()
            || self.hardened().is_some()
    }

    /// Doesn't stop liquids nor what falls.
    pub fn is_passable(self) -> bool {
        self == Self::Air || self.is_liquid() || self.is_fragile()
    }
}

/// What a place becomes because of the liquids around it. None if it stays.
pub fn flow(world: &World, position: IVec3) -> Option<Block> {
    let block = world.block(position);
    if block.is_portal() {
        return (!crate::is_portal_whole(world, position)).then_some(Block::Air);
    }
    let above = world.block(position + IVec3::Y);
    if let Some(concrete) = block.hardened() {
        let sides = SIDES.iter().map(|side| world.block(position + side));
        let is_wet = sides.chain([above]).any(Block::is_water);
        return is_wet.then_some(concrete);
    }
    if block.is_lava() {
        let touches = SIDES
            .iter()
            .any(|side| world.block(position + side).is_water());
        if touches || above.is_water() {
            return Some(match block {
                Block::Lava => Block::Obsidian,
                _ => Block::Cobblestone,
            });
        }
    }
    if block.is_water() && above.is_lava() {
        return Some(Block::Stone);
    }
    if block.is_source() || !block.is_passable() {
        return None;
    }
    let wanted =
        flow_of(world, position, Liquid::Water).or_else(|| flow_of(world, position, Liquid::Lava));
    match wanted {
        Some(wanted) => (wanted != block).then_some(wanted),
        None => block.is_liquid().then_some(Block::Air),
    }
}

// shortcut: spreads on all sides, not only toward the closest hole like in Minecraft.
fn flow_of(world: &World, position: IVec3, liquid: Liquid) -> Option<Block> {
    if liquid.strength(world.block(position + IVec3::Y)) > 0 {
        return Some(liquid.fall());
    }
    let (mut sources, mut best) = (0, 0);
    for side in SIDES {
        let block = world.block(position + side);
        let is_source = block == liquid.source();
        sources += is_source as u32;
        // Over a hole, it goes down instead.
        if is_source || !world.block(position + side - IVec3::Y).is_passable() {
            best = best.max(liquid.strength(block));
        }
    }
    let below = world.block(position - IVec3::Y);
    let is_held = !below.is_passable() || below == Block::Water;
    if liquid == Liquid::Water && sources >= 2 && is_held {
        return Some(Block::Water);
    }
    liquid.flows().get(best.checked_sub(2)?).copied()
}

/// Where a liquid pushes. Its length is 1, or 0 when it is calm.
pub fn current(world: &World, position: IVec3) -> DVec3 {
    let Some(liquid) = world.block(position).liquid() else {
        return DVec3::ZERO;
    };
    let here = liquid.strength(world.block(position)) as f64;
    let push = |side: &IVec3| {
        let next = world.block(position + side);
        let strength = match liquid.strength(next) as f64 {
            0.0 if !next.is_passable() => here,
            strength => strength,
        };
        side.as_dvec3() * (here - strength)
    };
    // Sources only push toward what flows out of them, not toward the shore.
    SIDES.iter().map(push).sum::<DVec3>().normalize_or_zero()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chunk, Column};
    use glam::IVec2;
    use std::sync::Arc;

    /// Stone up to y = 9.
    fn floor() -> World {
        let mut world = World::default();
        let air: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        for i in 0..32 * 32 {
            world.set_block(IVec3::new(i % 32, 9, i / 32), Block::Stone);
        }
        world
    }

    fn wait(world: &mut World) {
        for _ in 0..40 {
            let all = (0..32 * 32 * 12).map(|i| IVec3::new(i % 32, 5 + i / 1024, i / 32 % 32));
            let changes: Vec<_> = all.filter_map(|p| Some((p, flow(world, p)?))).collect();
            if changes.is_empty() {
                return;
            }
            for (position, block) in changes {
                world.set_block(position, block);
            }
        }
        panic!("it never settles");
    }

    fn count(world: &World, wanted: impl Fn(Block) -> bool) -> usize {
        let all = (0..32 * 32 * 12).map(|i| IVec3::new(i % 32, 5 + i / 1024, i / 32 % 32));
        all.filter(|p| wanted(world.block(*p))).count()
    }

    #[test]
    fn water_spreads_falls_and_dries() {
        let mut world = floor();
        let source = IVec3::new(15, 10, 15);
        world.set_block(source, Block::Water);
        wait(&mut world);
        assert_eq!(world.block(source + IVec3::X * 7), Block::WaterFlow1);
        assert_eq!(world.block(source + IVec3::X * 8), Block::Air);
        assert_eq!(count(&world, Block::is_water), 1 + 2 * 7 * 8);
        assert_eq!(current(&world, source + IVec3::X * 3), DVec3::X);
        // A hole takes it all.
        world.set_block(source + IVec3::new(2, -1, 0), Block::Air);
        wait(&mut world);
        assert_eq!(world.block(source + IVec3::new(2, -1, 0)), Block::WaterFall);
        // Around it, 5 blocks away.
        assert_eq!(world.block(source + IVec3::X * 3), Block::WaterFlow3);
        world.set_block(source, Block::Air);
        wait(&mut world);
        assert_eq!(count(&world, Block::is_water), 0);
        // Two sources make a third one between them.
        world.set_block(source, Block::Water);
        world.set_block(source + IVec3::Z * 2, Block::Water);
        wait(&mut world);
        assert_eq!(world.block(source + IVec3::Z), Block::Water);
    }

    #[test]
    fn lava_becomes_stone_in_water() {
        let mut world = floor();
        let source = IVec3::new(15, 10, 15);
        world.set_block(source, Block::Lava);
        wait(&mut world);
        assert_eq!(count(&world, Block::is_lava), 1 + 2 * 3 * 4);
        world.set_block(source + IVec3::X * 6, Block::Water);
        wait(&mut world);
        assert!(count(&world, |block| block == Block::Cobblestone) > 0);
        assert_eq!(world.block(source), Block::Lava);
        world.set_block(source + IVec3::Y, Block::Water);
        wait(&mut world);
        assert_eq!(world.block(source), Block::Obsidian);
        assert_eq!(count(&world, Block::is_lava), 0);
    }
}
