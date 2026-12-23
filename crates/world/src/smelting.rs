//! What a furnace does. The times are those of Minecraft.

use crate::Block;

pub const SECONDS_TO_SMELT: f32 = 10.0;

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
            OakLog | JungleLog | SequoiaLog | AcaciaLog | Planks | CraftingTable | Chest => {
                Some(15.0)
            }
            WoodPickaxe | WoodAxe | WoodShovel | WoodSword => Some(10.0),
            BlazeRod => Some(120.0),
            Stick => Some(5.0),
            _ if self.is_wool() => Some(5.0),
            _ if self.is_carpet() => Some(3.35),
            _ => None,
        }
    }

    pub fn is_furnace(self) -> bool {
        matches!(self.base(), Self::Furnace | Self::LitFurnace)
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
            _ => {}
        }
        match self.base() {
            Self::Torch | Self::Fire | Self::JackOLantern | Self::EndRod | Self::Lantern => 14,
            Self::Beacon | Self::Glowstone | Self::EndPortal | Self::EndGateway => 14,
            Self::Portal | Self::PortalAlongZ => 11,
            _ if self.is_lava() => 14,
            Self::LitFurnace => 13,
            _ => 0,
        }
    }
}
