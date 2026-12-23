//! What a furnace does. The times are those of Minecraft.

use crate::Block;

pub const SECONDS_TO_SMELT: f32 = 10.0;

/// The ones that wait, and the same ones at work.
const FURNACES: [(Block, Block); 3] = [
    (Block::Furnace, Block::LitFurnace),
    (Block::Smoker, Block::LitSmoker),
    (Block::BlastFurnace, Block::LitBlastFurnace),
];

impl Block {
    pub fn smelts_to(self) -> Option<Self> {
        use Block::*;
        match self {
            IronOre => Some(IronIngot),
            GoldOre => Some(GoldIngot),
            CoalOre => Some(Coal),
            DiamondOre => Some(Diamond),
            NetherQuartzOre => Some(Quartz),
            Sand | RedSand => Some(Glass),
            Cobblestone => Some(Stone),
            Netherrack => Some(NetherBrick),
            ClayBall => Some(Brick),
            Clay => Some(Terracotta),
            ChorusFruit => Some(PoppedChorusFruit),
            RawMutton => Some(CookedMutton),
            RawBeef => Some(CookedBeef),
            RawPork => Some(CookedPork),
            RawChicken => Some(CookedChicken),
            Cactus => Some(GreenDye),
            RawFish => Some(CookedFish),
            OakLog | JungleLog | SequoiaLog | AcaciaLog => Some(Charcoal),
            _ => None,
        }
    }

    /// How long it burns, if it does.
    pub fn seconds_of_fire(self) -> Option<f32> {
        use Block::*;
        match self.base() {
            LavaBucket => Some(1000.0),
            CoalBlock => Some(800.0),
            Coal | Charcoal => Some(80.0),
            OakLog | JungleLog | SequoiaLog | AcaciaLog | Planks | CraftingTable | Chest
            | Barrel => Some(15.0),
            WoodPickaxe | WoodAxe | WoodShovel | WoodSword => Some(10.0),
            BlazeRod => Some(120.0),
            Stick => Some(5.0),
            _ if self.is_wool() => Some(5.0),
            _ if self.is_carpet() => Some(3.35),
            _ => None,
        }
    }

    pub fn is_furnace(self) -> bool {
        let flat = self.flat();
        FURNACES
            .iter()
            .any(|(out, lit)| flat == *out || flat == *lit)
    }

    /// The same furnace with a fire in it, or without.
    pub fn with_fire(self, is_lit: bool) -> Self {
        let flat = self.flat();
        let mut furnaces = FURNACES.iter();
        match furnaces.find(|(out, lit)| flat == *out || flat == *lit) {
            Some((_, lit)) if is_lit => lit.facing_to(self.facing()),
            Some((out, _)) => out.facing_to(self.facing()),
            None => self,
        }
    }

    /// Smokers only take food, and blast furnaces only ores.
    pub fn makes(self, thing: Self) -> Option<Self> {
        let made = thing.smelts_to()?;
        let is_taken = match self.with_fire(false).flat() {
            Self::Smoker => made.food().is_some(),
            Self::BlastFurnace => matches!(
                made,
                Self::IronIngot | Self::GoldIngot | Self::Coal | Self::Diamond | Self::Quartz
            ),
            _ => true,
        };
        is_taken.then_some(made)
    }

    /// How fast a furnace works, and burns what is in it.
    pub fn haste(self) -> f32 {
        match self.with_fire(false).flat() {
            Self::Smoker | Self::BlastFurnace => 2.0,
            _ => 1.0,
        }
    }

    /// On a campfire: only food.
    pub fn cooks_to(self) -> Option<Self> {
        Self::Smoker.makes(self)
    }

    /// How easily it catches fire, up to 100. 0 for most.
    pub fn burning(self) -> u32 {
        match self.material() {
            _ if self.is_log() => 25,
            Self::Planks if self.base() != Self::Ladder => 30,
            Self::Bookshelf => 40,
            Self::CoalBlock => 5,
            Self::HayBale => 60,
            _ if self.is_leaves() => 60,
            _ if self.is_wool() || self.is_carpet() => 70,
            Self::TallGrass | Self::DryGrass | Self::Fern | Self::DeadBush => 100,
            Self::RedFlower | Self::YellowFlower | Self::BlueFlower => 100,
            Self::Tnt => 100,
            _ => 0,
        }
    }

    /// How far its light goes, in blocks. 0 for most.
    pub fn light(self) -> u8 {
        match self.flat() {
            Self::RedstoneTorch | Self::WallRedstoneTorch => return 7,
            Self::LitRedstoneLamp => return 14,
            Self::OffCampfire => return 0,
            _ => {}
        }
        match self.base() {
            Self::Torch | Self::Fire | Self::JackOLantern | Self::EndRod | Self::Lantern => 14,
            Self::Campfire => 14,
            Self::Beacon | Self::Glowstone | Self::EndPortal | Self::EndGateway => 14,
            Self::Portal | Self::PortalAlongZ => 11,
            _ if self.is_lava() => 14,
            Self::LitFurnace | Self::LitSmoker | Self::LitBlastFurnace => 13,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_furnace_has_its_own_work() {
        use Block::*;
        let made = |furnace: Block| [IronOre, RawBeef, Sand].map(|thing| furnace.makes(thing));
        assert_eq!(
            made(FurnaceEast),
            [Some(IronIngot), Some(CookedBeef), Some(Glass)]
        );
        assert_eq!(made(LitSmokerWest), [None, Some(CookedBeef), None]);
        assert_eq!(made(BlastFurnace), [Some(IronIngot), None, None]);
        assert_eq!(SmokerEast.with_fire(true), LitSmokerEast);
        assert_eq!(LitSmokerEast.with_fire(false), SmokerEast);
        assert_eq!(LitBlastFurnaceEast.drop(), BlastFurnace);
        assert!(LitSmoker.is_furnace() && !Barrel.is_furnace());
        assert_eq!((Campfire.light(), OffCampfire.light()), (14, 0));
    }
}
