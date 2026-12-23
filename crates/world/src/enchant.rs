//! How long tools last, and the powers they can get.

use crate::{Block, Tool};

/// Levels of the powers of a thing, in the order of `Block::powers`.
pub type Levels = [u8; POWERS];

/// The most that one thing can have.
pub const POWERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Sharpness,
    Looting,
    Efficiency,
    Fortune,
    SilkTouch,
    Strength,
    Infinity,
    Protection,
    FeatherFalling,
    Respiration,
    Unbreaking,
    /// Pushes further, by hand or with arrows.
    Knockback,
    Punch,
    /// Set fire, by hand or with arrows.
    FireAspect,
    Flame,
    /// Hurts who hits.
    Thorns,
    /// Experience repairs it.
    Mending,
    /// For fishing: faster, and better.
    Lure,
    SeaLuck,
    /// Of crossbows: faster to load, three arrows, and through people.
    QuickCharge,
    Multishot,
    Piercing,
    /// Of tridents: hurts more in water, comes back, and calls lightning.
    Impaling,
    Loyalty,
    Channeling,
}

impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sharpness => "Sharpness",
            Self::Looting => "Looting",
            Self::Efficiency => "Efficiency",
            Self::Fortune => "Fortune",
            Self::SilkTouch => "Silk Touch",
            Self::Strength => "Power",
            Self::Infinity => "Infinity",
            Self::Protection => "Protection",
            Self::FeatherFalling => "Feather Falling",
            Self::Respiration => "Respiration",
            Self::Unbreaking => "Unbreaking",
            Self::Knockback => "Knockback",
            Self::Punch => "Punch",
            Self::FireAspect => "Fire Aspect",
            Self::Flame => "Flame",
            Self::Thorns => "Thorns",
            Self::Mending => "Mending",
            Self::Lure => "Lure",
            Self::SeaLuck => "Luck of the Sea",
            Self::QuickCharge => "Quick Charge",
            Self::Multishot => "Multishot",
            Self::Piercing => "Piercing",
            Self::Impaling => "Impaling",
            Self::Loyalty => "Loyalty",
            Self::Channeling => "Channeling",
        }
    }

    pub fn most(self) -> u8 {
        match self {
            Self::Sharpness | Self::Efficiency | Self::Strength | Self::Impaling => 5,
            Self::Protection | Self::FeatherFalling | Self::Piercing => 4,
            Self::Looting | Self::Fortune | Self::Respiration | Self::Unbreaking => 3,
            Self::Thorns | Self::Lure | Self::SeaLuck => 3,
            Self::QuickCharge | Self::Loyalty => 3,
            Self::Multishot | Self::Channeling => 1,
            Self::Knockback | Self::Punch | Self::FireAspect => 2,
            Self::SilkTouch | Self::Infinity | Self::Flame | Self::Mending => 1,
        }
    }
}

impl Block {
    /// How many uses before it breaks.
    pub fn durability(self) -> Option<u16> {
        const TOOLS: [u16; 4] = [59, 131, 250, 1561];
        const MATERIALS: [u16; 4] = [5, 15, 7, 33];
        const PIECES: [u16; 4] = [11, 16, 15, 13];
        match self {
            Self::Shears => Some(238),
            Self::Bow => Some(384),
            Self::Crossbow | Self::LoadedCrossbow => Some(465),
            Self::Trident => Some(250),
            Self::Shield => Some(336),
            Self::Elytra => Some(432),
            Self::FlintAndSteel | Self::FishingRod => Some(64),
            _ => {
                let tool = self.tool().map(|(_, level)| TOOLS[level as usize - 1]);
                let armor = |(material, piece): (usize, usize)| MATERIALS[material] * PIECES[piece];
                tool.or(self.armor().map(armor))
            }
        }
    }

    /// What repairs it on an anvil.
    pub fn repaired_with(self) -> Option<Self> {
        use Block::*;
        const TOOLS: [Block; 4] = [Planks, Cobblestone, IronIngot, Diamond];
        const ARMOR: [Block; 4] = [Leather, IronIngot, GoldIngot, Diamond];
        if self == Elytra {
            return Some(Leather);
        }
        if self == Shield {
            return Some(Planks);
        }
        let tool = self.tool().map(|(_, level)| TOOLS[level as usize - 1]);
        tool.or(self.armor().map(|(material, _)| ARMOR[material]))
    }

    /// What it can get: the main one first. The place of each is saved with worlds.
    pub fn powers(self) -> [Option<Power>; POWERS] {
        use Power::*;
        const NONE: [Option<Power>; POWERS] = [None; POWERS];
        let [first, third, fourth, fifth, sixth] = match (self.tool(), self.armor()) {
            (Some((Tool::Sword, _)), _) => [
                Some(Sharpness),
                Some(Looting),
                None,
                Some(Knockback),
                Some(FireAspect),
            ],
            (Some((Tool::Hoe, _)), _) => return NONE,
            (Some(_), _) => [Some(Efficiency), Some(Fortune), Some(SilkTouch), None, None],
            (_, Some((_, 0))) => [Some(Protection), Some(Respiration), None, None, None],
            (_, Some((_, 1))) => [Some(Protection), None, None, Some(Thorns), None],
            (_, Some((_, 3))) => [Some(Protection), Some(FeatherFalling), None, None, None],
            (_, Some(_)) => [Some(Protection), None, None, None, None],
            _ if self == Self::Bow => [
                Some(Strength),
                Some(Infinity),
                None,
                Some(Punch),
                Some(Flame),
            ],
            _ if self.base() == Self::Crossbow => [
                Some(QuickCharge),
                Some(Piercing),
                None,
                Some(Multishot),
                None,
            ],
            _ if self == Self::Trident => {
                [Some(Impaling), Some(Loyalty), None, Some(Channeling), None]
            }
            _ if self == Self::FishingRod => [Some(Lure), Some(SeaLuck), None, None, None],
            _ => return NONE,
        };
        let others = [Some(Unbreaking), Some(Mending)];
        [
            first, others[0], third, fourth, fifth, sixth, others[1], None,
        ]
    }

    pub fn can_be_enchanted(self) -> bool {
        self.powers()[0].is_some()
    }

    /// The powers a table gives. `strength` goes from 1 to 30, `luck` is any number.
    pub fn enchanted(self, strength: u32, luck: u32) -> Levels {
        let mut levels = [0; POWERS];
        for (place, power) in self.powers().into_iter().enumerate() {
            let Some(power) = power else {
                continue;
            };
            let level = (strength * power.most() as u32).div_ceil(30) as u8;
            let luck = luck.rotate_right(place as u32 * 7);
            if place == 0 {
                levels[0] = level;
            } else if luck % 64
                < if power == Power::Mending {
                    strength / 4
                } else {
                    strength + 10
                }
            {
                levels[place] = level.saturating_sub((luck >> 6 & 1) as u8).max(1);
            }
        }
        // Those two can't be together.
        if self.powers()[3] == Some(Power::SilkTouch) && levels[2] > 0 {
            levels[3] = 0;
        }
        levels
    }

    /// Those of two things of this kind, together: two of the same level make
    /// the next one.
    pub fn merged(self, first: Levels, second: Levels) -> Levels {
        let mut levels: Levels = std::array::from_fn(|place| {
            let most = self.powers()[place].map_or(0, Power::most);
            let (a, b) = (first[place], second[place]);
            let next = (a == b && a > 0) as u8;
            (a.max(b) + next).min(most)
        });
        if self.powers()[3] == Some(Power::SilkTouch) && levels[2] > 0 && levels[3] > 0 {
            levels[if first[2] > 0 { 3 } else { 2 }] = 0;
        }
        levels
    }

    /// With more of them, coal and gems fall more often.
    pub fn is_multiplied(self) -> bool {
        matches!(
            self,
            Self::CoalOre
                | Self::DiamondOre
                | Self::LapisOre
                | Self::RedstoneOre
                | Self::NetherQuartzOre
        )
    }

    /// Points for who breaks it.
    pub fn experience(self, luck: u32) -> u32 {
        match self {
            Self::CoalOre => luck % 3,
            Self::DiamondOre => 3 + luck % 5,
            Self::LapisOre | Self::NetherQuartzOre => 2 + luck % 4,
            Self::RedstoneOre => 1 + luck % 5,
            Self::Spawner => 20,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_tables_give_more() {
        use Block::*;
        assert_eq!(DiamondPickaxe.durability(), Some(1561));
        assert_eq!(IronChestplate.durability(), Some(240));
        assert_eq!(Stick.durability(), None);
        assert!(!Stick.can_be_enchanted() && !WoodHoe.can_be_enchanted());
        for block in Block::ALL.into_iter().filter(|b| b.can_be_enchanted()) {
            assert!(block.durability().is_some() && block.most_in_slot() == 1);
            for luck in 0..500 {
                let luck = luck * 0x9e37_79b9_u32.wrapping_mul(luck);
                let best = block.enchanted(30, luck);
                assert_eq!(best[0], block.powers()[0].unwrap().most());
                assert_eq!(block.enchanted(1, luck)[0], 1);
                for (level, power) in best.into_iter().zip(block.powers()) {
                    assert!(level <= power.map_or(0, Power::most));
                }
                assert!(
                    !DiamondPickaxe.enchanted(30, luck)[2..]
                        .iter()
                        .all(|l| *l > 0)
                );
            }
        }
    }
}
