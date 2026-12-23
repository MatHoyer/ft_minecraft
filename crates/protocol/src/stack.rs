use world::{Block, Levels, Power};

use crate::Wire;

/// Things of the same kind in a slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub block: Block,
    pub count: u32,
    /// How many times it was used.
    pub wear: u16,
    pub levels: Levels,
}

impl Stack {
    pub const fn new(block: Block, count: u32) -> Self {
        Self {
            block,
            count,
            wear: 0,
            levels: [0; 4],
        }
    }

    /// A shulker box, and the number of what is in it, up to 24 bits. It goes
    /// where others have their wear and levels.
    pub fn boxed(number: u32) -> Self {
        Self {
            wear: (number & 0xfff) as u16,
            levels: std::array::from_fn(|place| (number >> (12 + place * 3) & 7) as u8),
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
        self.levels != [0; 4] && self.block.effect().is_none() && self.block != Block::ShulkerBox
    }

    /// With its powers.
    pub fn title(&self) -> String {
        if let Some(effect) = self.block.effect() {
            let power = self.levels[0];
            let name = self.block.name();
            return match (effect.is_instant(), effect.level(power)) {
                (true, level) => format!("{name}: level {level}"),
                (_, 1) => format!("{name}: {} seconds", effect.seconds(power)),
                (_, level) => {
                    format!("{name}: level {level}, {} seconds", effect.seconds(power))
                }
            };
        }
        let powers = self.block.powers().into_iter().flatten();
        let powers: Vec<String> = powers
            .map(|power| (power, self.level(power)))
            .filter(|(_, level)| *level > 0)
            .map(|(power, level)| format!("{} {level}", power.name()))
            .collect();
        match powers.is_empty() {
            true => self.block.name(),
            false => format!("{}: {}", self.block.name(), powers.join(", ")),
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

/// Repairs the first with what it is made of, or puts two of the same together.
pub fn forge(first: &Stack, second: &Stack) -> Option<Forged> {
    let most = first.block.durability().filter(|_| first.count > 0)?;
    if second.count == 0 {
        return None;
    }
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

/// 8 bits for the count, 12 for the wear, and 3 for each level. Worlds from
/// before tools could wear out only have the count, and this is the same number.
impl Wire for Stack {
    fn write(&self, out: &mut Vec<u8>) {
        self.block.write(out);
        let mut packed = self.count.min(0xff) | (self.wear.min(0xfff) as u32) << 8;
        for (place, level) in self.levels.iter().enumerate() {
            packed |= ((level & 7) as u32) << (20 + place * 3);
        }
        packed.write(out);
    }

    fn read(input: &mut &[u8]) -> Option<Self> {
        let block = Wire::read(input)?;
        let packed = u32::read(input)?;
        Some(Self {
            block,
            count: packed & 0xff,
            wear: (packed >> 8 & 0xfff) as u16,
            levels: std::array::from_fn(|place| (packed >> (20 + place * 3) & 7) as u8),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anvils_repair_and_put_powers_together() {
        let tool = |wear, levels| Stack {
            wear,
            levels,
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
    }

    #[test]
    fn everything_fits_and_old_worlds_can_be_read() {
        let sword = Stack {
            block: Block::DiamondSword,
            count: 1,
            wear: 1560,
            levels: [5, 3, 2, 0],
        };
        let mut bytes = Vec::new();
        sword.write(&mut bytes);
        assert_eq!(Stack::read(&mut bytes.as_slice()), Some(sword.clone()));
        assert_eq!(sword.level(Power::Looting), 2);
        assert_eq!(sword.level(Power::Fortune), 0);
        assert!(sword.title().contains("Sharpness 5"));
        let old = [&[Block::Dirt as u8][..], &64_u32.to_le_bytes()].concat();
        assert_eq!(
            Stack::read(&mut old.as_slice()),
            Some(Stack::new(Block::Dirt, 64))
        );
    }
}
