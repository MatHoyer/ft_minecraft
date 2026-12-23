#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    Air,
    Water,
    Stone,
    Dirt,
    Grass,
    JungleGrass,
    SwampGrass,
    SavannaGrass,
    Mud,
    Sand,
    Sandstone,
    RedSand,
    RedClay,
    OrangeClay,
    PaleClay,
    Snow,
    CoalOre,
    IronOre,
    GoldOre,
    DiamondOre,
    OakLog,
    JungleLog,
    SequoiaLog,
    AcaciaLog,
    OakLeaves,
    JungleLeaves,
    SequoiaLeaves,
    AcaciaLeaves,
    Cactus,
    TallGrass,
    DryGrass,
    Fern,
    RedFlower,
    YellowFlower,
    BlueFlower,
    RedMushroom,
    BrownMushroom,
    DeadBush,
    // New ones go at the end: saved worlds use these numbers.
    Planks,
    Stick,
    WoodPickaxe,
    WoodAxe,
    WoodShovel,
    WoodSword,
    StonePickaxe,
    StoneAxe,
    StoneShovel,
    StoneSword,
    IronPickaxe,
    IronAxe,
    IronShovel,
    IronSword,
    DiamondPickaxe,
    DiamondAxe,
    DiamondShovel,
    DiamondSword,
    Cobblestone,
    CraftingTable,
    Furnace,
    LitFurnace,
    Torch,
    Glass,
    Coal,
    Charcoal,
    IronIngot,
    GoldIngot,
    Diamond,
    Chest,
    Door,
    Bed,
    // The rest only exists in the world: other directions, and halves.
    FurnaceEast,
    FurnaceNorth,
    FurnaceWest,
    LitFurnaceEast,
    LitFurnaceNorth,
    LitFurnaceWest,
    ChestEast,
    ChestNorth,
    ChestWest,
    ClosedDoor,
    ClosedDoorEast,
    ClosedDoorNorth,
    ClosedDoorWest,
    OpenDoor,
    OpenDoorEast,
    OpenDoorNorth,
    OpenDoorWest,
    ClosedDoorTop,
    OpenDoorTop,
    BedFoot,
    BedFootEast,
    BedFootNorth,
    BedFootWest,
    BedHead,
    BedHeadEast,
    BedHeadNorth,
    BedHeadWest,
    // Things again.
    Wool,
    Shears,
    RawMutton,
    CookedMutton,
    RawBeef,
    CookedBeef,
    RawPork,
    CookedPork,
    RawChicken,
    CookedChicken,
    RottenFlesh,
    Leather,
    Feather,
    WoodHoe,
    StoneHoe,
    IronHoe,
    DiamondHoe,
    Seeds,
    Wheat,
    Bread,
    Carrot,
    Farmland,
    WetFarmland,
    WheatStage0,
    WheatStage1,
    WheatStage2,
    WheatStage3,
    WheatStage4,
    WheatStage5,
    WheatStage6,
    WheatStage7,
    CarrotStage0,
    CarrotStage1,
    CarrotStage2,
    CarrotStage3,
    Bow,
    Arrow,
    String,
    Flint,
    Bone,
    BoneMeal,
    Gunpowder,
    EnderPearl,
    Gravel,
    LeatherHelmet,
    LeatherChestplate,
    LeatherLeggings,
    LeatherBoots,
    IronHelmet,
    IronChestplate,
    IronLeggings,
    IronBoots,
    GoldHelmet,
    GoldChestplate,
    GoldLeggings,
    GoldBoots,
    DiamondHelmet,
    DiamondChestplate,
    DiamondLeggings,
    DiamondBoots,
    WaterFlow1,
    WaterFlow2,
    WaterFlow3,
    WaterFlow4,
    WaterFlow5,
    WaterFlow6,
    WaterFlow7,
    WaterFall,
    Lava,
    LavaFlow1,
    LavaFlow2,
    LavaFlow3,
    LavaFall,
    Obsidian,
    Bucket,
    WaterBucket,
    LavaBucket,
    FlintAndSteel,
    Fire,
    Tnt,
    Bedrock,
    Netherrack,
    SoulSand,
    NetherBrick,
    Glowstone,
    Spawner,
    Portal,
    PortalAlongZ,
    GlowstoneDust,
    GoldNugget,
    BlazeRod,
    BlazePowder,
    EyeOfEnder,
    StoneBrick,
    EndStone,
    EndFrame,
    FullEndFrame,
    EndPortal,
    DragonEgg,
    Emerald,
    LapisOre,
    SugarCane,
    Bookshelf,
    EnchantingTable,
    Lapis,
    Paper,
    Book,
}

impl Block {
    /// In the same order as the enum, so that `ALL[block as usize] == block`.
    pub const ALL: [Self; 204] = {
        use Block::*;
        [
            Air,
            Water,
            Stone,
            Dirt,
            Grass,
            JungleGrass,
            SwampGrass,
            SavannaGrass,
            Mud,
            Sand,
            Sandstone,
            RedSand,
            RedClay,
            OrangeClay,
            PaleClay,
            Snow,
            CoalOre,
            IronOre,
            GoldOre,
            DiamondOre,
            OakLog,
            JungleLog,
            SequoiaLog,
            AcaciaLog,
            OakLeaves,
            JungleLeaves,
            SequoiaLeaves,
            AcaciaLeaves,
            Cactus,
            TallGrass,
            DryGrass,
            Fern,
            RedFlower,
            YellowFlower,
            BlueFlower,
            RedMushroom,
            BrownMushroom,
            DeadBush,
            Planks,
            Stick,
            WoodPickaxe,
            WoodAxe,
            WoodShovel,
            WoodSword,
            StonePickaxe,
            StoneAxe,
            StoneShovel,
            StoneSword,
            IronPickaxe,
            IronAxe,
            IronShovel,
            IronSword,
            DiamondPickaxe,
            DiamondAxe,
            DiamondShovel,
            DiamondSword,
            Cobblestone,
            CraftingTable,
            Furnace,
            LitFurnace,
            Torch,
            Glass,
            Coal,
            Charcoal,
            IronIngot,
            GoldIngot,
            Diamond,
            Chest,
            Door,
            Bed,
            FurnaceEast,
            FurnaceNorth,
            FurnaceWest,
            LitFurnaceEast,
            LitFurnaceNorth,
            LitFurnaceWest,
            ChestEast,
            ChestNorth,
            ChestWest,
            ClosedDoor,
            ClosedDoorEast,
            ClosedDoorNorth,
            ClosedDoorWest,
            OpenDoor,
            OpenDoorEast,
            OpenDoorNorth,
            OpenDoorWest,
            ClosedDoorTop,
            OpenDoorTop,
            BedFoot,
            BedFootEast,
            BedFootNorth,
            BedFootWest,
            BedHead,
            BedHeadEast,
            BedHeadNorth,
            BedHeadWest,
            Wool,
            Shears,
            RawMutton,
            CookedMutton,
            RawBeef,
            CookedBeef,
            RawPork,
            CookedPork,
            RawChicken,
            CookedChicken,
            RottenFlesh,
            Leather,
            Feather,
            WoodHoe,
            StoneHoe,
            IronHoe,
            DiamondHoe,
            Seeds,
            Wheat,
            Bread,
            Carrot,
            Farmland,
            WetFarmland,
            WheatStage0,
            WheatStage1,
            WheatStage2,
            WheatStage3,
            WheatStage4,
            WheatStage5,
            WheatStage6,
            WheatStage7,
            CarrotStage0,
            CarrotStage1,
            CarrotStage2,
            CarrotStage3,
            Bow,
            Arrow,
            String,
            Flint,
            Bone,
            BoneMeal,
            Gunpowder,
            EnderPearl,
            Gravel,
            LeatherHelmet,
            LeatherChestplate,
            LeatherLeggings,
            LeatherBoots,
            IronHelmet,
            IronChestplate,
            IronLeggings,
            IronBoots,
            GoldHelmet,
            GoldChestplate,
            GoldLeggings,
            GoldBoots,
            DiamondHelmet,
            DiamondChestplate,
            DiamondLeggings,
            DiamondBoots,
            WaterFlow1,
            WaterFlow2,
            WaterFlow3,
            WaterFlow4,
            WaterFlow5,
            WaterFlow6,
            WaterFlow7,
            WaterFall,
            Lava,
            LavaFlow1,
            LavaFlow2,
            LavaFlow3,
            LavaFall,
            Obsidian,
            Bucket,
            WaterBucket,
            LavaBucket,
            FlintAndSteel,
            Fire,
            Tnt,
            Bedrock,
            Netherrack,
            SoulSand,
            NetherBrick,
            Glowstone,
            Spawner,
            Portal,
            PortalAlongZ,
            GlowstoneDust,
            GoldNugget,
            BlazeRod,
            BlazePowder,
            EyeOfEnder,
            StoneBrick,
            EndStone,
            EndFrame,
            FullEndFrame,
            EndPortal,
            DragonEgg,
            Emerald,
            LapisOre,
            SugarCane,
            Bookshelf,
            EnchantingTable,
            Lapis,
            Paper,
            Book,
        ]
    };

    /// None if no block has this number.
    pub fn from_number(number: u8) -> Option<Self> {
        Self::ALL.get(number as usize).copied()
    }

    /// Small plants, and torches: two crossed images that we walk through.
    pub fn is_plant(self) -> bool {
        (Self::TallGrass as u8..=Self::DeadBush as u8).contains(&(self as u8))
            || matches!(self, Self::Torch | Self::Fire | Self::SugarCane)
            || self.is_crop()
    }

    /// Looks like an image in hands, not like a cube.
    pub fn is_flat(self) -> bool {
        self.is_item() || self.is_plant() || matches!(self, Self::Door | Self::Bed)
    }

    pub fn is_grass(self) -> bool {
        (Self::Grass as u8..=Self::SavannaGrass as u8).contains(&(self as u8))
    }

    pub fn is_log(self) -> bool {
        (Self::OakLog as u8..=Self::AcaciaLog as u8).contains(&(self as u8))
    }

    pub fn is_leaves(self) -> bool {
        (Self::OakLeaves as u8..=Self::AcaciaLeaves as u8).contains(&(self as u8))
    }

    /// Stops things that move.
    pub fn is_solid(self) -> bool {
        !matches!(
            self,
            Self::Air
                | Self::OpenDoor
                | Self::OpenDoorEast
                | Self::OpenDoorNorth
                | Self::OpenDoorWest
                | Self::OpenDoorTop
        ) && !self.is_plant()
            && !self.is_liquid()
            && !self.is_portal()
            && self != Self::EndPortal
    }

    /// Completely hides what is behind.
    pub fn is_opaque(self) -> bool {
        self.is_solid()
            && !self.is_leaves()
            && !matches!(self, Self::Glass | Self::Spawner)
            && !self.is_model()
    }

    /// Can be replaced when placing another block there.
    pub fn is_replaceable(self) -> bool {
        !self.is_solid()
            && !matches!(self, Self::Torch | Self::SugarCane)
            && !self.is_crop()
            && !self.is_model()
    }

    /// Found in new worlds, not only made by players.
    pub fn is_natural(self) -> bool {
        self.is_breakable() && (self as u8) < Self::Planks as u8
            || matches!(self, Self::Gravel | Self::LapisOre | Self::SugarCane)
    }

    /// See `seconds_to_break`.
    pub(crate) fn hardness(self) -> f64 {
        use Block::*;
        match self.base() {
            Bedrock | EndFrame | FullEndFrame => f64::INFINITY,
            EndStone | DragonEgg => 3.0,
            Obsidian => 50.0,
            Spawner => 5.0,
            NetherBrick => 2.0,
            Netherrack => 0.4,
            Glowstone => 0.3,
            EnchantingTable => 5.0,
            Bookshelf => 1.5,
            LapisOre | CoalOre | IronOre | GoldOre | DiamondOre => 3.0,
            Furnace | LitFurnace => 3.5,
            CraftingTable | Chest => 2.5,
            Door => 3.0,
            Bed => 0.2,
            Tnt => 0.0,
            OakLog | JungleLog | SequoiaLog | AcaciaLog | Planks | Cobblestone => 2.0,
            Stone | StoneBrick => 1.5,
            RedClay | OrangeClay | PaleClay => 1.25,
            Sandstone | Wool => 0.8,
            Grass | JungleGrass | SwampGrass | SavannaGrass | Farmland | WetFarmland | Gravel => {
                0.6
            }
            Cactus => 0.4,
            Glass => 0.3,
            Snow => 0.2,
            _ if self.is_leaves() => 0.2,
            _ if self.is_solid() => 0.5,
            _ => 0.0,
        }
    }

    /// Explosions leave it there.
    pub fn is_blast_proof(self) -> bool {
        self == Self::Obsidian || self.hardness().is_infinite()
    }

    /// Can be pointed at, and broken unless it is bedrock.
    pub fn is_breakable(self) -> bool {
        self != Self::Air && !self.is_liquid() && !self.is_portal() && self != Self::EndPortal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_match_blocks() {
        for (number, block) in Block::ALL.into_iter().enumerate() {
            assert_eq!(block as usize, number);
        }
        assert_eq!(Block::ALL.last(), Some(&Block::Book), "one is missing");
        assert_eq!(Block::from_number(255), None);
    }
}
