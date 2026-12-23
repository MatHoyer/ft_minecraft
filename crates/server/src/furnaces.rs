//! Furnaces keep working while nobody looks at them.

use protocol::{Stack, Wire};
use world::{Block, SECONDS_TO_SMELT};

use crate::pockets::{EMPTY, take};

pub const INPUT: usize = 0;
pub const FUEL: usize = 1;
pub const OUTPUT: usize = 2;

#[derive(Clone)]
pub struct Furnace {
    pub slots: [Stack; 3],
    /// Seconds of fire left, out of how many.
    fire: f32,
    whole_fire: f32,
    /// Seconds spent on what is melting.
    spent: f32,
}

impl Default for Furnace {
    fn default() -> Self {
        Self {
            slots: [EMPTY; 3],
            fire: 0.0,
            whole_fire: 1.0,
            spent: 0.0,
        }
    }
}

impl Furnace {
    pub fn is_lit(&self) -> bool {
        self.fire > 0.0
    }

    /// The fire left and the work done, up to 255.
    pub fn progress(&self) -> (u8, u8) {
        let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0) as u8;
        (
            part(self.fire / self.whole_fire),
            part(self.spent / SECONDS_TO_SMELT),
        )
    }

    /// What comes next, if there is room for it.
    fn result(&self, furnace: Block) -> Option<Block> {
        let [input, _, output] = &self.slots;
        let result = furnace.makes(input.block)?;
        let fits =
            output.count == 0 || output.block == result && output.count < result.most_in_slot();
        fits.then_some(result)
    }

    /// `furnace` is the block it is in. Returns true if a slot changed.
    pub fn tick(&mut self, furnace: Block, seconds: f32) -> bool {
        let seconds = seconds * furnace.haste();
        let mut changed = false;
        self.fire = (self.fire - seconds).max(0.0);
        let result = self.result(furnace);
        if !self.is_lit()
            && result.is_some()
            && let Some(fire) = self.slots[FUEL].block.seconds_of_fire()
        {
            take(&mut self.slots[FUEL], 1);
            (self.fire, self.whole_fire) = (fire, fire);
            changed = true;
        }
        match result {
            Some(block) if self.is_lit() => {
                self.spent += seconds;
                if self.spent >= SECONDS_TO_SMELT {
                    self.spent = 0.0;
                    take(&mut self.slots[INPUT], 1);
                    let count = self.slots[OUTPUT].count + 1;
                    self.slots[OUTPUT] = Stack::new(block, count);
                    changed = true;
                }
            }
            Some(_) => self.spent = (self.spent - seconds * 2.0).max(0.0),
            None => self.spent = 0.0,
        }
        changed
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        self.slots.to_vec().write(out);
        for number in [self.fire, self.whole_fire, self.spent] {
            number.write(out);
        }
    }

    pub fn read(input: &mut &[u8]) -> Option<Self> {
        let slots: Vec<Stack> = Wire::read(input)?;
        Some(Self {
            slots: slots.try_into().ok()?,
            fire: Wire::read(input)?,
            whole_fire: Wire::read(input)?,
            spent: Wire::read(input)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_coal_smelts_eight_ores_and_survives_a_save() {
        let mut furnace = Furnace::default();
        let stack = |block, count| Stack::new(block, count);
        furnace.slots[INPUT] = stack(Block::IronOre, 10);
        furnace.tick(Block::Furnace, 1.0);
        assert!(!furnace.is_lit(), "burns nothing");
        furnace.slots[FUEL] = stack(Block::Coal, 1);
        for _ in 0..20 * 45 {
            furnace.tick(Block::Furnace, 0.05);
        }
        assert_eq!(furnace.slots[OUTPUT].count, 4);
        let mut bytes = Vec::new();
        furnace.write(&mut bytes);
        let mut furnace = Furnace::read(&mut bytes.as_slice()).unwrap();
        for _ in 0..20 * 100 {
            furnace.tick(Block::Furnace, 0.05);
        }
        let counts = furnace.slots.clone().map(|slot| slot.count);
        assert!(matches!(counts, [2 | 3, 0, 7 | 8]), "{counts:?}");
        assert_eq!(furnace.slots[OUTPUT].block, Block::IronIngot);
        assert!(!furnace.is_lit());

        // Another thing in the way: nothing burns for nothing.
        furnace.slots = [
            stack(Block::Sand, 1),
            stack(Block::Stick, 1),
            stack(Block::Stone, 1),
        ];
        furnace.tick(Block::Furnace, 1.0);
        assert_eq!(furnace.slots[FUEL].count, 1);
    }
}
