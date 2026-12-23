//! How long tools last, and the powers they can get.

use crate::{Block, Tool};

/// Levels of the powers of a thing, in the order of `Block::powers`.
pub type Levels = [u8; POWERS];

/// The most that one thing can have.
pub const POWERS: usize = 8;

/// How many powers a book can have: their numbers take 5 bits of its `Levels`,
/// and their levels 3.
pub const POWERS_IN_BOOK: usize = 3;

/// Books keep their places in `Power::ALL`: new ones go at the end.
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
    pub const ALL: [Self; 25] = [
        Self::Sharpness,
        Self::Looting,
        Self::Efficiency,
        Self::Fortune,
        Self::SilkTouch,
        Self::Strength,
        Self::Infinity,
        Self::Protection,
        Self::FeatherFalling,
        Self::Respiration,
        Self::Unbreaking,
        Self::Knockback,
        Self::Punch,
        Self::FireAspect,
        Self::Flame,
        Self::Thorns,
        Self::Mending,
        Self::Lure,
        Self::SeaLuck,
        Self::QuickCharge,
        Self::Multishot,
        Self::Piercing,
        Self::Impaling,
        Self::Loyalty,
        Self::Channeling,
    ];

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

/// The levels of a book with these powers, the first ones if there are too many.
pub fn book_of(powers: &[(Power, u8)]) -> Levels {
    let powers = powers.iter().take(POWERS_IN_BOOK).enumerate();
    let bits = powers.fold(0, |bits, (i, (power, level))| {
        bits | ((*power as u32 + 1) | ((*level as u32) << 5)) << (i * 8)
    });
    std::array::from_fn(|place| (bits >> (place * 3) & 7) as u8)
}

fn in_book(levels: Levels) -> Vec<(Power, u8)> {
    let bits = levels
        .iter()
        .rev()
        .fold(0, |bits, level| bits << 3 | *level as u32);
    (0..POWERS_IN_BOOK)
        .filter_map(|i| {
            let bits = bits >> (i * 8);
            let place = (bits & 31).checked_sub(1)?;
            Some((*Power::ALL.get(place as usize)?, (bits >> 5 & 7) as u8))
        })
        .collect()
}

/// What two books together have: see `Block::merged`.
pub fn merged_books(first: Levels, second: Levels) -> Levels {
    let mut powers = in_book(first);
    for (power, level) in in_book(second) {
        match powers.iter_mut().find(|(other, _)| *other == power) {
            Some((_, had)) if *had == level => *had = (level + 1).min(power.most()),
            Some((_, had)) => *had = level.max(*had),
            None => powers.push((power, level)),
        }
    }
    book_of(&powers)
}

/// Any power at any level: for treasures, and villagers. `luck` is any number.
pub fn random_book(luck: u32) -> Levels {
    let power = Power::ALL[luck as usize % Power::ALL.len()];
    let level = 1 + (luck / 64 % power.most() as u32) as u8;
    book_of(&[(power, level)])
}

impl Block {
    /// The powers it has, with these levels.
    pub fn powers_at(self, levels: Levels) -> Vec<(Power, u8)> {
        if self == Self::EnchantedBook {
            return in_book(levels);
        }
        let powers = self.powers().into_iter().zip(levels);
        powers
            .filter_map(|(power, level)| Some((power?, level)))
            .filter(|(_, level)| *level > 0)
            .collect()
    }

    /// The part of a book that works on it, as its own levels.
    pub fn from_book(self, book: Levels) -> Levels {
        let mut levels = [0; POWERS];
        for (power, level) in in_book(book) {
            if let Some(place) = self.powers().iter().position(|p| *p == Some(power)) {
                levels[place] = level;
            }
        }
        levels
    }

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
            return Some(PhantomMembrane);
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
        self == Self::Book || self.powers()[0].is_some()
    }

    /// The powers a table gives. `strength` goes from 1 to 30, `luck` is any number.
    pub fn enchanted(self, strength: u32, luck: u32) -> Levels {
        if self == Self::Book {
            let count = 1 + luck % (1 + strength / 12);
            let mut powers: Vec<(Power, u8)> = Vec::new();
            for i in 0..count {
                let which = luck.rotate_right(5 + i * 9) as usize % Power::ALL.len();
                let power = Power::ALL[which];
                // Mending is only for those who look for it.
                if power != Power::Mending && powers.iter().all(|(other, _)| *other != power) {
                    let level = (strength * power.most() as u32).div_ceil(30) as u8;
                    powers.push((power, level));
                }
            }
            if powers.is_empty() {
                powers.push((Power::Unbreaking, 1));
            }
            return book_of(&powers);
        }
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
        for block in Block::ALL.into_iter().filter(|b| b.powers()[0].is_some()) {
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

    #[test]
    fn books_keep_their_powers() {
        for (place, power) in Power::ALL.into_iter().enumerate() {
            assert_eq!(power as usize, place);
            let book = [(power, power.most()), (Power::Mending, 1)];
            assert!(book_of(&book).iter().all(|level| *level < 8));
            assert_eq!(Block::EnchantedBook.powers_at(book_of(&book)), book);
        }
        for luck in 0..500_u32 {
            let luck = luck.wrapping_mul(0x9e37_79b9);
            for strength in [1, 15, 30] {
                let powers = Block::EnchantedBook.powers_at(Block::Book.enchanted(strength, luck));
                assert!((1..=POWERS_IN_BOOK).contains(&powers.len()));
                assert!(
                    powers
                        .iter()
                        .all(|(p, level)| (1..=p.most()).contains(level))
                );
            }
        }
        let [a, b] = [Power::Sharpness, Power::Looting].map(|power| (power, 2));
        let both = merged_books(book_of(&[a, b]), book_of(&[a]));
        assert_eq!(both, book_of(&[(Power::Sharpness, 3), b]));
        assert_eq!(Block::DiamondSword.from_book(both)[..3], [3, 0, 2]);
        assert_eq!(Block::DiamondPickaxe.from_book(both), [0; POWERS]);
    }
}
