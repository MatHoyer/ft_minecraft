//! What blocks become in hands, and what tools do to blocks.
//! The numbers are those of Minecraft.

use crate::{Block, Dyed};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pickaxe,
    Axe,
    Shovel,
    Sword,
    Hoe,
}

/// How many times faster than by hand, for wood, stone, iron and diamond.
const TOOL_SPEEDS: [f64; 4] = [2.0, 4.0, 6.0, 8.0];

impl Block {
    /// Lives in pockets and hands, never in the world.
    pub fn is_item(self) -> bool {
        (Self::Stick as u16..=Self::DiamondSword as u16).contains(&(self as u16))
            || (Self::Shears as u16..=Self::Carrot as u16).contains(&(self as u16))
            || (Self::Bow as u16..=Self::EnderPearl as u16).contains(&(self as u16))
            || self.armor().is_some()
            || matches!(
                self,
                Self::ShulkerShell
                    | Self::Boat
                    | Self::Minecart
                    | Self::ChestMinecart
                    | Self::Shield
                    | Self::Saddle
            )
            || matches!(self, Self::GoldenApple | Self::MilkBucket | Self::Egg)
            || (Self::OrangeDye as u16..=Self::InkSac as u16).contains(&(self as u16))
            || (Self::FishingRod as u16..=Self::CookedFish as u16).contains(&(self as u16))
            || (Self::Bucket as u16..=Self::FlintAndSteel as u16).contains(&(self as u16))
            || matches!(self, Self::Emerald | Self::SlimeBall | Self::Apple)
            || matches!(
                self,
                Self::Quartz
                    | Self::NetherStar
                    | Self::Snowball
                    | Self::PumpkinSeeds
                    | Self::Elytra
                    | Self::FireworkRocket
                    | Self::CocoaBeans
                    | Self::Cookie
                    | Self::NameTag
                    | Self::IronNugget
                    | Self::ClayBall
                    | Self::Brick
                    | Self::ItemFrame
                    | Self::ArmorStand
                    | Self::Compass
                    | Self::Clock
                    | Self::DiscMeadow
                    | Self::DiscWaltz
                    | Self::DiscFair
                    | Self::DiscNight
                    | Self::EnchantedBook
                    | Self::Lead
                    | Self::PhantomMembrane
                    | Self::Honeycomb
                    | Self::IronHorseArmor
                    | Self::GoldHorseArmor
                    | Self::DiamondHorseArmor
                    | Self::HoneyBottle
                    | Self::SweetBerries
                    | Self::SlowFallingPotion
                    | Self::SplashSlowFallingPotion
                    | Self::Crossbow
                    | Self::LoadedCrossbow
                    | Self::Trident
                    | Self::Map
            )
            || (Self::Lapis as u16..=Self::Book as u16).contains(&(self as u16))
            || (Self::GlowstoneDust as u16..=Self::EyeOfEnder as u16).contains(&(self as u16))
            || (Self::EndCrystal as u16..=Self::PoppedChorusFruit as u16).contains(&(self as u16))
            || (Self::NetherWart as u16..=Self::SplashInvisibilityPotion as u16)
                .contains(&(self as u16))
            || (Self::Coal as u16..=Self::Diamond as u16).contains(&(self as u16))
    }

    /// How many fit in a slot.
    pub fn most_in_slot(self) -> u32 {
        match self {
            Self::Shears | Self::Bow | Self::Elytra | Self::ShulkerBox | Self::Boat => 1,
            Self::FishingRod
            | Self::Minecart
            | Self::ChestMinecart
            | Self::MilkBucket
            | Self::Cake => 1,
            Self::Shield | Self::Saddle | Self::EnchantedBook | Self::HoneyBottle => 1,
            Self::Crossbow | Self::LoadedCrossbow | Self::Trident => 1,
            Self::WaterBucket | Self::LavaBucket | Self::FlintAndSteel => 1,
            Self::EnderPearl | Self::Bucket | Self::Sign => 16,
            Self::Egg | Self::Snowball => 16,
            _ if self.is_bottled() || self.disc().is_some() => 1,
            _ if self.horse_armor().is_some() => 1,
            _ if self.tool().is_some() || self.armor().is_some() => 1,
            _ => 64,
        }
    }

    /// What comes out when it breaks. Air for nothing.
    pub fn drop(self) -> Self {
        use Block::*;
        match self.base() {
            Stone => Cobblestone,
            CoalOre => Coal,
            DiamondOre => Diamond,
            LapisOre => Lapis,
            RedstoneOre => Redstone,
            NetherQuartzOre => Quartz,
            Bookshelf => Book,
            Melon => MelonSlice,
            LitFurnace => Furnace,
            FullBeehive => Beehive,
            BeeNest | FullBeeNest => Air,
            LitSmoker => Smoker,
            LitBlastFurnace => BlastFurnace,
            Cake | Glass | GlassPane | Ice | PackedIce | InfestedStoneBrick | Fire | Spawner
            | Bedrock | Portal | PortalAlongZ | EndFrame | FullEndFrame | EndPortal
            | EndGateway => Air,
            Grass | JungleGrass | SwampGrass | SavannaGrass | Farmland | WetFarmland => Dirt,
            _ if matches!(self.dyed(), Some((Dyed::Glass | Dyed::Pane, _))) => Air,
            base => base,
        }
    }

    /// Which tool it is, and how good: from 1, wood, to 4, diamond.
    pub fn tool(self) -> Option<(Tool, u8)> {
        if (Self::WoodHoe as u16..=Self::DiamondHoe as u16).contains(&(self as u16)) {
            return Some((Tool::Hoe, (self as u16 - Self::WoodHoe as u16) as u8 + 1));
        }
        let number = (self as u16).checked_sub(Self::WoodPickaxe as u16)?;
        let tool = match number % 4 {
            0 => Tool::Pickaxe,
            1 => Tool::Axe,
            2 => Tool::Shovel,
            _ => Tool::Sword,
        };
        (number < 16).then_some((tool, number as u8 / 4 + 1))
    }

    fn best_tool(self) -> Option<Tool> {
        use Block::*;
        match self.material() {
            _ if self.is_furnace() => Some(Tool::Pickaxe),
            Stone | Cobblestone | MossyCobblestone | Sandstone | RedClay | OrangeClay
            | PaleClay | CoalOre | IronOre | GoldOre | DiamondOre | Obsidian | Netherrack
            | NetherBrick | Bricks | Terracotta | Spawner | StoneBrick | EndStone | LapisOre
            | RedstoneOre | StonePressurePlate | StoneButton | Piston | StickyPiston
            | IronTrapdoor | IronDoor | EmeraldBlock | LapisBlock | RedstoneBlock | CoalBlock
            | EnchantingTable | IronBlock | GoldBlock | DiamondBlock | Anvil | ChippedAnvil
            | DamagedAnvil | Purpur | BrewingStand | EndStoneBrick | PurpurPillar | ShulkerBox
            | Rail | Ice | PackedIce | PoweredRail | DetectorRail | Hopper | IronBars | Lantern
            | Chain | NetherQuartzOre | QuartzBlock | Observer | Dispenser | Dropper => {
                Some(Tool::Pickaxe)
            }
            OakLog | JungleLog | SequoiaLog | AcaciaLog | Planks | CraftingTable | Chest | Door
            | Bookshelf | Sign | ChorusPlant | ChorusFlower | Melon | Pumpkin | CarvedPumpkin
            | JackOLantern | Trapdoor | NoteBlock | Barrel | Campfire | Jukebox | BeeNest
            | FullBeeNest | Beehive | FullBeehive => Some(Tool::Axe),
            Dirt | Grass | JungleGrass | SwampGrass | SavannaGrass | Mud | Sand | RedSand
            | Snow | SoulSand | Farmland | WetFarmland | Gravel => Some(Tool::Shovel),
            Cobweb => Some(Tool::Sword),
            Clay => Some(Tool::Shovel),
            _ if let Some((dyed, _)) = self.dyed() => match dyed {
                Dyed::Terracotta | Dyed::Concrete => Some(Tool::Pickaxe),
                Dyed::Powder => Some(Tool::Shovel),
                Dyed::Glass | Dyed::Pane => None,
            },
            _ => None,
        }
    }

    /// What appears in the world when using it on a block.
    pub fn placed(self) -> Option<Self> {
        match self {
            Self::WaterBucket => Some(Self::Water),
            Self::LavaBucket => Some(Self::Lava),
            Self::FlintAndSteel => Some(Self::Fire),
            _ if self.is_item() => self.planted(),
            _ => Some(self),
        }
    }

    /// What stays in hand after that.
    pub fn left_over(self) -> Option<Self> {
        match self {
            Self::WaterBucket | Self::LavaBucket => Some(Self::Bucket),
            Self::FlintAndSteel => Some(self),
            _ => None,
        }
    }

    /// The bucket with this in it.
    pub fn in_bucket(self) -> Option<Self> {
        match self {
            Self::Water => Some(Self::WaterBucket),
            Self::Lava => Some(Self::LavaBucket),
            _ => None,
        }
    }

    pub fn seconds_to_break(self, held: Block) -> f64 {
        self.seconds_to_dig(held, 0)
    }

    /// Seconds to break it while holding something, with this level of
    /// `Power::Efficiency`.
    pub fn seconds_to_dig(self, held: Block, efficiency: u8) -> f64 {
        let speed = match held.tool() {
            Some((tool, level)) if Some(tool) == self.best_tool() => {
                let bonus = match efficiency {
                    0 => 0.0,
                    level => (level as f64).powi(2) + 1.0,
                };
                TOOL_SPEEDS[level as usize - 1] + bonus
            }
            _ => 1.0,
        };
        let patience = if self.drops_with(held) { 1.5 } else { 5.0 };
        self.hardness() * patience / speed
    }

    /// The worst pickaxe that gets something out of it.
    pub fn needed_pickaxe(self) -> Option<Block> {
        use Block::*;
        match self.material() {
            Stone | Cobblestone | MossyCobblestone | Sandstone | CoalOre => Some(WoodPickaxe),
            ChippedAnvil | DamagedAnvil => Some(WoodPickaxe),
            _ if self.is_furnace() => Some(WoodPickaxe),
            Anvil | Purpur | BrewingStand | Hopper => Some(WoodPickaxe),
            NetherQuartzOre | QuartzBlock | Observer | Dispenser | Dropper => Some(WoodPickaxe),
            Lantern | Chain | CoalBlock | RedstoneBlock | IronBars | IronTrapdoor | IronDoor => {
                Some(WoodPickaxe)
            }
            IronBlock | LapisBlock => Some(StonePickaxe),
            GoldBlock | DiamondBlock | EmeraldBlock => Some(IronPickaxe),
            Netherrack | NetherBrick | Spawner | StoneBrick | EndStone | EnchantingTable => {
                Some(WoodPickaxe)
            }
            RedClay | OrangeClay | PaleClay | EndStoneBrick | PurpurPillar => Some(WoodPickaxe),
            Bricks | Terracotta => Some(WoodPickaxe),
            _ if matches!(self.dyed(), Some((Dyed::Terracotta | Dyed::Concrete, _))) => {
                Some(WoodPickaxe)
            }
            IronOre | LapisOre => Some(StonePickaxe),
            GoldOre | DiamondOre | RedstoneOre => Some(IronPickaxe),
            Obsidian => Some(DiamondPickaxe),
            _ => None,
        }
    }

    /// Whether breaking it with this gives something.
    pub fn drops_with(self, held: Block) -> bool {
        let Some((_, needed)) = self.needed_pickaxe().and_then(Self::tool) else {
            return true;
        };
        matches!(held.tool(), Some((Tool::Pickaxe, level)) if level >= needed)
    }

    /// Out of 20, when hitting someone with it.
    pub fn damage(self) -> u8 {
        match self.tool() {
            Some((Tool::Sword, level)) => 5 + level * 2 - 1,
            Some((Tool::Axe, level)) => 4 + level,
            _ if self == Self::Trident => 9,
            _ => 4,
        }
    }

    /// What those who never run out can choose from: neither what only the world
    /// makes, nor what nobody could break.
    pub fn is_offered(self) -> bool {
        self == self.base()
            && !self.is_liquid()
            && !self.is_crop()
            && !self.is_farmland()
            && !self.is_portal()
            && !matches!(
                self,
                Self::Air
                    | Self::LitFurnace
                    | Self::LitSmoker
                    | Self::FullBeeNest
                    | Self::FullBeehive
                    | Self::LitBlastFurnace
                    | Self::Fire
                    | Self::Bedrock
            )
            && !matches!(self, Self::EndPortal | Self::EndFrame | Self::FullEndFrame)
            && self != Self::EndGateway
    }

    /// "WoodPickaxe" becomes "Wood pickaxe".
    pub fn name(self) -> String {
        if self.base() == Self::Bed {
            return "Red bed".into();
        }
        let mut name = String::new();
        for letter in format!("{:?}", self.base()).chars() {
            if letter.is_uppercase() && !name.is_empty() {
                name.push(' ');
                name.push(letter.to_ascii_lowercase());
            } else {
                name.push(letter);
            }
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_tools_dig_faster_and_deeper() {
        use Block::*;
        assert_eq!(DiamondSword.tool(), Some((Tool::Sword, 4)));
        assert_eq!(Stick.tool(), None);
        assert_eq!(IronAxe.name(), "Iron axe");
        let times = [Air, WoodPickaxe, StonePickaxe, IronPickaxe, DiamondPickaxe]
            .map(|held| Stone.seconds_to_break(held));
        assert!(times.is_sorted_by(|a, b| a > b), "{times:?}");
        assert_eq!(
            Dirt.seconds_to_break(DiamondPickaxe),
            Dirt.seconds_to_break(Air)
        );
        assert!(Stone.drops_with(WoodPickaxe) && !Stone.drops_with(Air));
        assert!(!IronOre.drops_with(WoodPickaxe));
        assert!(IronOre.drops_with(StonePickaxe) && !DiamondOre.drops_with(StonePickaxe));
        assert!(DiamondOre.drops_with(IronPickaxe) && !DiamondOre.drops_with(DiamondShovel));
    }
}
