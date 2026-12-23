//! What grows.

use glam::IVec3;

use crate::{Block, Tool, World};

/// From just planted to ripe.
const CROPS: [&[Block]; 6] = {
    use Block::*;
    [
        &[
            WheatStage0,
            WheatStage1,
            WheatStage2,
            WheatStage3,
            WheatStage4,
            WheatStage5,
            WheatStage6,
            WheatStage7,
        ],
        &[CarrotStage0, CarrotStage1, CarrotStage2, CarrotStage3],
        &[MelonStem0, MelonStem1, MelonStem2, MelonStem3],
        &[NetherWartStage0, NetherWartStage1, NetherWartStage2],
        &[PumpkinStem0, PumpkinStem1, PumpkinStem2, PumpkinStem3],
        &[BerryBush0, BerryBush1, BerryBush2, BerryBush3],
    ]
};

impl Block {
    fn crop(self) -> Option<(&'static [Block], usize)> {
        CROPS.iter().find_map(|stages| {
            let stage = stages.iter().position(|block| *block == self)?;
            Some((*stages, stage))
        })
    }

    pub fn is_crop(self) -> bool {
        self.crop().is_some()
    }

    /// From 0, just planted, to 1, ripe. None for the rest.
    pub fn ripeness(self) -> Option<f32> {
        let (stages, stage) = self.crop()?;
        Some(stage as f32 / (stages.len() - 1) as f32)
    }

    /// The next stage, unless it is ripe.
    pub fn grown(self) -> Option<Self> {
        let next = match self.flat() {
            Self::CocoaGreen => Some(Self::CocoaYellow),
            Self::CocoaYellow => Some(Self::CocoaRipe),
            _ => None,
        };
        if let Some(next) = next {
            return Some(next.facing_to(self.facing()));
        }
        let (stages, stage) = self.crop()?;
        stages.get(stage + 1).copied()
    }

    /// Crops with fewer stages take longer for each.
    pub fn stages(self) -> usize {
        self.crop().map_or(0, |(stages, _)| stages.len())
    }

    /// What a ripe stem makes, beside it.
    pub fn fruit(self) -> Option<Self> {
        match self {
            Self::MelonStem3 => Some(Self::Melon),
            Self::PumpkinStem3 => Some(Self::Pumpkin),
            _ => None,
        }
    }

    pub fn is_stem(self) -> bool {
        CROPS[2].contains(&self) || CROPS[4].contains(&self)
    }

    pub fn is_wart(self) -> bool {
        CROPS[3].contains(&self)
    }

    /// Of sweet berries.
    pub fn is_bush(self) -> bool {
        CROPS[5].contains(&self)
    }

    /// It stings, and slows down.
    pub fn has_thorns(self) -> bool {
        self.is_bush() && self != Self::BerryBush0
    }

    /// Of a bush: how many berries can be taken, at least.
    pub fn berries(self) -> Option<u32> {
        match self {
            Self::BerryBush2 => Some(1),
            Self::BerryBush3 => Some(2),
            _ => None,
        }
    }

    /// Whether a crop can grow on it.
    pub fn feeds(self, crop: Self) -> bool {
        if crop.is_bush() {
            return self.is_farmland() || self.can_be_tilled() || self == Self::Mud;
        }
        match crop.is_wart() {
            true => self == Self::SoulSand,
            false => self.is_farmland(),
        }
    }

    /// The crop that comes out of it, on the ground it needs.
    pub fn planted(self) -> Option<Self> {
        match self {
            Self::Seeds => Some(Self::WheatStage0),
            Self::Carrot => Some(Self::CarrotStage0),
            Self::MelonSeeds => Some(Self::MelonStem0),
            Self::PumpkinSeeds => Some(Self::PumpkinStem0),
            Self::NetherWart => Some(Self::NetherWartStage0),
            Self::CocoaBeans => Some(Self::CocoaGreen),
            Self::SweetBerries => Some(Self::BerryBush0),
            _ => None,
        }
    }

    /// Hangs on the side of a jungle trunk.
    pub fn is_cocoa(self) -> bool {
        (Self::CocoaGreen as u16..=Self::CocoaRipeWest as u16).contains(&(self as u16))
    }

    pub fn is_farmland(self) -> bool {
        matches!(self, Self::Farmland | Self::WetFarmland)
    }

    pub fn is_hoe(self) -> bool {
        matches!(self.tool(), Some((Tool::Hoe, _)))
    }

    /// A hoe turns it into farmland.
    pub fn can_be_tilled(self) -> bool {
        self == Self::Dirt || self.is_grass()
    }

    /// See `nature.rs` in the server.
    pub fn changes_alone(self) -> bool {
        self.is_grass()
            || self.is_farmland()
            || self.is_crop()
            || self.is_sapling()
            || self.is_cocoa()
            || self.is_lava()
            || self.layers() > 0
            || self == Self::Ice
            || matches!(self, Self::Fire | Self::SugarCane | Self::ChorusFlower)
    }

    /// What falls when it breaks, if luck changes it, instead of itself. `luck` is any number.
    pub fn harvest(self, held: Self, luck: u32) -> Option<[(Self, u32); 2]> {
        use Block::*;
        let is_ripe = self.ripeness() == Some(1.0);
        Some(match self {
            TallGrass | DryGrass | Fern if held == Shears => return None,
            TallGrass | DryGrass | Fern => [(Seeds, luck.is_multiple_of(8) as u32), (Air, 0)],
            Cobweb if held != Shears => [(String, 1), (Air, 0)],
            _ if self.is_leaves() && held != Shears => {
                let sapling = match self {
                    OakLeaves => OakSapling,
                    JungleLeaves => JungleSapling,
                    SequoiaLeaves => SequoiaSapling,
                    _ => AcaciaSapling,
                };
                // Of 200: the numbers of Minecraft.
                match luck % 200 {
                    0..10 => [(sapling, 1), (Air, 0)],
                    10..14 => [(Stick, 1 + luck / 200 % 2), (Air, 0)],
                    14 if self == OakLeaves => [(Apple, 1), (Air, 0)],
                    _ => [(Air, 0); 2],
                }
            }
            _ if self.material() == Snow => match (held.tool(), self.layers()) {
                (Some((Tool::Shovel, _)), 0) => [(Snowball, 4), (Air, 0)],
                (Some((Tool::Shovel, _)), layers) => [(Snowball, layers as u32), (Air, 0)],
                _ => [(Air, 0); 2],
            },
            Gravel if luck.is_multiple_of(10) => [(Flint, 1), (Air, 0)],
            Clay => [(ClayBall, 4), (Air, 0)],
            LapisOre if self.drops_with(held) => [(Lapis, 4 + luck % 5), (Air, 0)],
            RedstoneOre if self.drops_with(held) => [(Redstone, 4 + luck % 2), (Air, 0)],
            ChorusPlant => [(ChorusFruit, luck % 2), (Air, 0)],
            Bookshelf => [(Book, 3), (Air, 0)],
            Campfire | OffCampfire => [(Charcoal, 2), (Air, 0)],
            Glowstone => [(GlowstoneDust, 2 + luck % 3), (Air, 0)],
            DeadBush if held != Shears => [(Stick, luck % 3), (Air, 0)],
            CarrotStage3 => [(Carrot, 2 + luck % 4), (Air, 0)],
            _ if self.flat() == CocoaRipe => [(CocoaBeans, 3), (Air, 0)],
            Melon => [(MelonSlice, 3 + luck % 5), (Air, 0)],
            _ if CROPS[2].contains(&self) => [(MelonSeeds, 1 + luck % 2), (Air, 0)],
            _ if CROPS[4].contains(&self) => [(PumpkinSeeds, 1 + luck % 2), (Air, 0)],
            NetherWartStage2 => [(NetherWart, 2 + luck % 3), (Air, 0)],
            _ if self.is_wart() => [(NetherWart, 1), (Air, 0)],
            _ if self.is_bush() => match self.berries() {
                Some(count) => [(SweetBerries, count + luck % 2), (Air, 0)],
                None => [(Air, 0); 2],
            },
            _ if CROPS[1].contains(&self) => [(Carrot, 1), (Air, 0)],
            _ if is_ripe => [(Wheat, 1), (Seeds, 1 + luck % 3)],
            _ if self.is_crop() => [(Seeds, 1), (Air, 0)],
            _ => return None,
        })
    }
}

/// What saplings grow in.
pub fn can_hold_sapling(world: &World, position: IVec3) -> bool {
    let ground = world.block(position - IVec3::Y);
    ground.is_grass() || ground.is_farmland() || matches!(ground, Block::Dirt | Block::Mud)
}

/// Stems stand on something, or hang on another stem that does.
pub(crate) fn can_hold_chorus(world: &World, position: IVec3) -> bool {
    let is_up = |place: IVec3| {
        let below = world.block(place - IVec3::Y);
        matches!(below, Block::EndStone | Block::ChorusPlant)
    };
    let hangs = |side: &IVec3| {
        let beside = position + side;
        world.block(beside) == Block::ChorusPlant && is_up(beside)
    };
    is_up(position) || crate::FACINGS.iter().any(hangs)
}

/// Sugar cane grows on itself, or on soft ground beside water.
pub fn can_hold_cane(world: &World, position: IVec3) -> bool {
    let below = position - IVec3::Y;
    let sides = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
    match world.block(below) {
        Block::SugarCane => true,
        Block::Dirt | Block::Sand | Block::RedSand | Block::Mud => sides
            .iter()
            .any(|side| world.block(below + side).is_water()),
        ground => {
            ground.is_grass()
                && sides
                    .iter()
                    .any(|side| world.block(below + side).is_water())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cocoa_grows_on_jungle_trunks_only() {
        use glam::IVec2;
        let mut world = World::default();
        let air = std::array::from_fn(|_| std::sync::Arc::new(crate::Chunk::filled(Block::Air)));
        world.columns.insert(IVec2::ZERO, air);
        let log = IVec3::new(5, 40, 5);
        for facing in crate::FACINGS {
            let mut pod = Block::CocoaBeans.planted().unwrap().facing_to(facing);
            for beans in [None, None, Some([(Block::CocoaBeans, 3), (Block::Air, 0)])] {
                assert!(pod.is_cocoa() && pod.facing() == facing && !pod.is_replaceable());
                assert_eq!(pod.harvest(Block::Air, 0), beans);
                assert_eq!(pod.drop(), Block::CocoaBeans);
                world.set_block(log + facing, pod);
                for (holder, holds) in [(Block::JungleLog, true), (Block::OakLog, false)] {
                    world.set_block(log, holder);
                    assert_eq!(world.is_held(log + facing), holds);
                }
                pod = pod.grown().unwrap_or(pod);
            }
            assert_eq!(pod.grown(), None);
        }
    }

    #[test]
    fn bushes_give_berries_and_grow_on_grass() {
        let bush = Block::SweetBerries.planted().unwrap();
        assert!(Block::Grass.feeds(bush) && !Block::Stone.feeds(bush));
        assert!(!Block::Grass.feeds(Block::WheatStage0));
        assert!(!bush.has_thorns() && !bush.is_used_by_hand());
        let ripe = std::iter::successors(Some(bush), |bush| bush.grown()).last();
        assert_eq!(ripe, Some(Block::BerryBush3));
        let ripe = Block::BerryBush3;
        assert!(ripe.has_thorns() && ripe.is_used_by_hand() && ripe.is_plant());
        let berries = ripe.harvest(Block::Air, 1).unwrap()[0];
        assert_eq!(berries, (Block::SweetBerries, 3));
    }

    #[test]
    fn crops_grow_until_ripe() {
        for seed in [Block::Seeds, Block::Carrot] {
            let mut crop = seed.planted().unwrap();
            assert_eq!(crop.ripeness(), Some(0.0));
            assert_eq!(crop.harvest(Block::Air, 5).unwrap()[0], (seed, 1));
            while let Some(next) = crop.grown() {
                assert!(crop.is_plant() && next.ripeness() > crop.ripeness());
                crop = next;
            }
            assert_eq!(crop.ripeness(), Some(1.0));
        }
        let [wheat, seeds] = Block::WheatStage7.harvest(Block::Air, 5).unwrap();
        assert_eq!((wheat, seeds), ((Block::Wheat, 1), (Block::Seeds, 3)));
        assert!(Block::TallGrass.harvest(Block::Shears, 0).is_none());
        assert!(Block::Cobweb.harvest(Block::Shears, 0).is_none());
        assert!(Block::Dirt.harvest(Block::Air, 0).is_none());
    }
}
