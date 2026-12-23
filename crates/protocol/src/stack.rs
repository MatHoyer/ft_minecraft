use world::{Block, Levels, POWERS, Power};

use crate::{
    Wire,
    wire::{read_number, write_number},
};

/// Things of the same kind in a slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub block: Block,
    pub count: u32,
    /// How many times it was used.
    pub wear: u16,
    pub levels: Levels,
    /// Given on an anvil. Empty for most.
    pub name: String,
}

impl Stack {
    pub const fn new(block: Block, count: u32) -> Self {
        Self {
            block,
            count,
            wear: 0,
            levels: [0; POWERS],
            name: String::new(),
        }
    }

    /// A shulker box, and the number of what is in it, up to 24 bits. It goes
    /// where others have their wear and levels.
    pub fn boxed(number: u32) -> Self {
        Self {
            wear: (number & 0xfff) as u16,
            levels: std::array::from_fn(|place| match place < FIRST_LEVELS {
                true => (number >> (12 + place * 3) & 7) as u8,
                false => 0,
            }),
            ..Self::new(Block::ShulkerBox, 1)
        }
    }

    pub fn box_number(&self) -> Option<u32> {
        let high = self
            .levels
            .iter()
            .rev()
            .fold(0, |all, level| all << 3 | *level as u32);
        (self.block == Block::ShulkerBox).then_some(high << 12 | self.wear as u32)
    }

    /// Wings never break, but stop working just before.
    pub fn can_glide(&self) -> bool {
        let most = Block::Elytra.durability().unwrap_or(0);
        self.block == Block::Elytra && self.count > 0 && self.wear + 1 < most
    }

    /// 0 without it.
    pub fn level(&self, power: Power) -> u8 {
        let place = self.block.powers().iter().position(|p| *p == Some(power));
        place.map_or(0, |place| self.levels[place])
    }

    pub fn is_enchanted(&self) -> bool {
        self.levels != [0; POWERS]
            && self.block.effect().is_none()
            && self.block != Block::ShulkerBox
    }

    /// The one it was given, or the one of its kind.
    pub fn name(&self) -> String {
        match self.name.is_empty() {
            true => self.block.name(),
            false => self.name.clone(),
        }
    }

    /// With its powers.
    pub fn title(&self) -> String {
        if let Some(effect) = self.block.effect() {
            let power = self.levels[0];
            let name = self.name();
            return match (effect.is_instant(), effect.level(power)) {
                (true, level) => format!("{name}: level {level}"),
                (_, 1) => format!("{name}: {} seconds", effect.seconds(power)),
                (_, level) => {
                    format!("{name}: level {level}, {} seconds", effect.seconds(power))
                }
            };
        }
        let powers = self.block.powers_at(self.levels).into_iter();
        let powers: Vec<String> = powers
            .map(|(power, level)| format!("{} {level}", power.name()))
            .collect();
        match powers.is_empty() {
            true => self.name(),
            false => format!("{}: {}", self.name(), powers.join(", ")),
        }
    }
}

/// What an anvil makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Forged {
    pub made: Stack,
    /// The levels it takes.
    pub price: u32,
    /// How many of the second things it takes.
    pub used: u32,
}

const NAME_LETTERS: usize = 30;

/// What things can be called.
pub fn stack_name(text: &str) -> String {
    let letters = text.chars().filter(|letter| (' '..='~').contains(letter));
    letters.take(NAME_LETTERS).collect()
}

/// Repairs the first with the second if there is one, and calls it `name`.
pub fn forge(first: &Stack, second: &Stack, name: &str) -> Option<Forged> {
    if first.count == 0 {
        return None;
    }
    let mut forged = match second.count {
        0 => Forged {
            made: first.clone(),
            price: 0,
            used: 0,
        },
        _ => repair(first, second)?,
    };
    let name = name.trim();
    if name != first.name {
        forged.made.name = name.into();
        forged.price += 1;
    }
    (forged.price > 0).then_some(forged)
}

/// With what it is made of, with a book, or puts two of the same together.
fn repair(first: &Stack, second: &Stack) -> Option<Forged> {
    if second.block == Block::EnchantedBook {
        let levels = match first.block {
            Block::EnchantedBook => world::merged_books(first.levels, second.levels),
            block => block.merged(first.levels, block.from_book(second.levels)),
        };
        let made = Stack {
            levels,
            ..first.clone()
        };
        let before = first.block.powers_at(first.levels);
        let after = made.block.powers_at(levels);
        // Cheaper than two tools.
        let new = after.iter().filter(|power| !before.contains(power));
        let price = new.map(|(_, level)| *level as u32).sum();
        return (price > 0).then_some(Forged {
            made,
            price,
            used: 1,
        });
    }
    let most = first.block.durability()?;
    if first.block.repaired_with() == Some(second.block) {
        let per_unit = most.div_ceil(4);
        let used = (first.wear.div_ceil(per_unit) as u32).min(second.count);
        let wear = first.wear.saturating_sub(per_unit * used as u16);
        let made = Stack {
            wear,
            ..first.clone()
        };
        return (used > 0).then_some(Forged {
            made,
            price: used,
            used,
        });
    }
    if second.block != first.block {
        return None;
    }
    let left = |stack: &Stack| most.saturating_sub(stack.wear) as u32;
    let together = left(first) + left(second) + most as u32 * 12 / 100;
    let made = Stack {
        wear: most - together.min(most as u32) as u16,
        levels: first.block.merged(first.levels, second.levels),
        ..first.clone()
    };
    let raised = made.levels.iter().zip(first.levels);
    let raised: u32 = raised
        .filter(|(new, old)| *new > old)
        .map(|(new, _)| *new as u32)
        .sum();
    let price = 2 * raised + if made.wear < first.wear { 2 } else { 0 };
    (price > 0).then_some(Forged {
        made,
        price,
        used: 1,
    })
}

/// 7 bits for the count, one for whether a name follows, 12 for the wear, and 3
/// for each level. Worlds from
/// before tools could wear out only have the count, and this is the same number.
const NAMED: u32 = 0x80;
/// How many levels fit there. When there are others, this is added to the number
/// of the block, and they come last.
const FIRST_LEVELS: usize = 4;
const MORE_LEVELS: u16 = 0x8000;

impl Wire for Stack {
    fn write(&self, out: &mut Vec<u8>) {
        let (first, others) = self.levels.split_at(FIRST_LEVELS);
        let pack = |levels: &[u8]| {
            levels
                .iter()
                .rev()
                .fold(0, |all, level| all << 3 | (level & 7) as u32)
        };
        let has_more = others.iter().any(|level| *level > 0);
        let number = self.block as u16 | if has_more { MORE_LEVELS } else { 0 };
        write_number(number, out);
        let mut packed = self.count.min(0x7f) | (self.wear.min(0xfff) as u32) << 8;
        packed |= pack(first) << 20;
        if self.name.is_empty() {
            packed.write(out);
        } else {
            (packed | NAMED).write(out);
            self.name.write(out);
        }
        if has_more {
            pack(others).write(out);
        }
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        let number = read_number(input)?;
        let block = Block::from_number(number & !MORE_LEVELS)?;
        let packed = u32::read(input)?;
        let name = match packed & NAMED {
            0 => String::new(),
            _ => Wire::read(input)?,
        };
        let others = match number & MORE_LEVELS {
            0 => 0,
            _ => u32::read(input)?,
        };
        Some(Self {
            block,
            count: packed & 0x7f,
            wear: (packed >> 8 & 0xfff) as u16,
            levels: std::array::from_fn(|place| {
                let (levels, place) = match place.checked_sub(FIRST_LEVELS) {
                    Some(place) => (others, place),
                    None => (packed >> 20, place),
                };
                (levels >> (place * 3) & 7) as u8
            }),
            name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anvils_repair_and_put_powers_together() {
        let forge = |first: &Stack, second: &Stack| super::forge(first, second, "");
        let tool = |wear, [a, b, c, d]: [u8; 4]| Stack {
            wear,
            levels: [a, b, c, d, 0, 0, 0, 0],
            ..Stack::new(Block::IronPickaxe, 1)
        };
        let iron = |count| Stack::new(Block::IronIngot, count);
        // 63 uses for each of 250.
        let forged = forge(&tool(100, [3, 0, 0, 0]), &iron(5)).unwrap();
        assert_eq!((forged.used, forged.price), (2, 2));
        assert_eq!(forged.made, tool(0, [3, 0, 0, 0]));
        assert_eq!(forge(&tool(200, [0; 4]), &iron(1)).unwrap().made.wear, 137);
        assert_eq!(forge(&tool(0, [0; 4]), &iron(1)), None);
        assert_eq!(
            forge(&tool(9, [0; 4]), &Stack::new(Block::Diamond, 1)),
            None
        );

        let forged = forge(&tool(200, [3, 1, 2, 0]), &tool(200, [3, 2, 0, 1])).unwrap();
        assert_eq!(forged.made, tool(120, [4, 2, 2, 0]), "one of the last two");
        assert_eq!((forged.used, forged.price), (1, 2 * (4 + 2) + 2));
        let best = tool(0, [5, 3, 0, 1]);
        assert_eq!(forge(&best, &best), None, "nothing gets better");

        // Books, on what they work on.
        let book = |powers: &[(Power, u8)]| Stack {
            levels: world::book_of(powers),
            ..Stack::new(Block::EnchantedBook, 1)
        };
        let fast = book(&[(Power::Efficiency, 3), (Power::Mending, 1)]);
        assert_eq!(fast.title(), "Enchanted book: Efficiency 3, Mending 1");
        let forged = forge(&tool(50, [3, 0, 0, 0]), &fast).unwrap();
        assert_eq!((forged.price, forged.used, forged.made.wear), (5, 1, 50));
        assert_eq!(forged.made.level(Power::Efficiency), 4);
        assert_eq!(forged.made.level(Power::Mending), 1);
        assert_eq!(forge(&best, &book(&[(Power::Lure, 3)])), None);
        assert_eq!(forge(&Stack::new(Block::Dirt, 1), &fast), None);
        assert_eq!(forge(&fast, &tool(0, [1; 4])), None);
        let better = forge(&fast, &book(&[(Power::Efficiency, 3)])).unwrap();
        let expected = book(&[(Power::Efficiency, 4), (Power::Mending, 1)]);
        assert_eq!((better.made, better.price), (expected, 4));

        // Anything can be named, and repaired at the same time.
        let nothing = Stack::new(Block::Air, 0);
        let dirt = Stack::new(Block::Dirt, 64);
        assert_eq!(super::forge(&nothing, &nothing, "Bob"), None);
        let named = super::forge(&dirt, &nothing, " Bob's  ").unwrap();
        assert_eq!((named.price, named.used, named.made.count), (1, 0, 64));
        assert_eq!(named.made.name(), "Bob's");
        assert_eq!(super::forge(&named.made, &nothing, "Bob's"), None);
        let plain = super::forge(&named.made, &nothing, "").unwrap();
        assert_eq!((plain.made, plain.price), (dirt, 1));
        let both = super::forge(&tool(100, [0; 4]), &iron(5), "Digger").unwrap();
        assert_eq!((both.price, both.made.wear), (3, 0));
        assert_eq!(stack_name("a\n\u{e9}b"), "ab");
    }

    #[test]
    fn everything_fits_and_old_worlds_can_be_read() {
        let sword = Stack {
            block: Block::DiamondSword,
            count: 1,
            wear: 1560,
            levels: [5, 3, 2, 0, 1, 2, 1, 0],
            name: "Biter".into(),
        };
        let mut bytes = Vec::new();
        sword.write(&mut bytes);
        assert_eq!(Stack::read(&mut bytes.as_slice()), Some(sword.clone()));
        assert_eq!(sword.level(Power::Looting), 2);
        assert_eq!(sword.level(Power::Fortune), 0);
        assert_eq!(sword.level(Power::FireAspect), 2);
        let plain = Stack {
            levels: [5, 3, 2, 0, 0, 0, 0, 0],
            ..sword.clone()
        };
        let mut shorter = Vec::new();
        plain.write(&mut shorter);
        assert_eq!(Stack::read(&mut shorter.as_slice()), Some(plain));
        assert!(shorter.len() < bytes.len());
        assert!(sword.title().contains("Sharpness 5"));
        assert!(sword.title().starts_with("Biter: "));
        let old = [&[Block::Dirt as u8][..], &64_u32.to_le_bytes()].concat();
        assert_eq!(
            Stack::read(&mut old.as_slice()),
            Some(Stack::new(Block::Dirt, 64))
        );
    }
}
