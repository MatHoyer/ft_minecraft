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

    /// 0 without it.
    pub fn level(&self, power: Power) -> u8 {
        let place = self.block.powers().iter().position(|p| *p == Some(power));
        place.map_or(0, |place| self.levels[place])
    }

    pub fn is_enchanted(&self) -> bool {
        self.levels != [0; 4]
    }

    /// With its powers.
    pub fn title(&self) -> String {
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
