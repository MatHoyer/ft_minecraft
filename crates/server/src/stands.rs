//! Brewing stands.

use protocol::{Stack, Wire};
use world::{Block, brew};

use crate::pockets::{EMPTY, take};

/// After the three bottles.
pub const INGREDIENT: usize = 3;
pub const FUEL: usize = 4;
pub const SLOTS: usize = 5;
const SECONDS_TO_BREW: f32 = 20.0;
/// How many times one blaze powder is enough for.
const USES_OF_FUEL: u8 = 20;

#[derive(Clone)]
pub struct Stand {
    pub slots: [Stack; SLOTS],
    fuel: u8,
    spent: f32,
}

impl Default for Stand {
    fn default() -> Self {
        Self {
            slots: [EMPTY; SLOTS],
            fuel: 0,
            spent: 0.0,
        }
    }
}

/// Whether a stack can go in this slot.
pub fn fits(slot: usize, block: Block) -> bool {
    match slot {
        INGREDIENT => block.is_ingredient(),
        FUEL => block == Block::BlazePowder,
        _ => block.is_bottled(),
    }
}

impl Stand {
    /// The fuel left and the work done, up to 255.
    pub fn progress(&self) -> (u8, u8) {
        let part = |value: f32| (value.clamp(0.0, 1.0) * 255.0) as u8;
        (
            part(self.fuel as f32 / USES_OF_FUEL as f32),
            part(self.spent / SECONDS_TO_BREW),
        )
    }

    fn brewed(&self, bottle: usize) -> Option<Stack> {
        let (stack, ingredient) = (&self.slots[bottle], &self.slots[INGREDIENT]);
        if stack.count == 0 || ingredient.count == 0 {
            return None;
        }
        let (block, power) = brew((stack.block, stack.levels[0]), ingredient.block)?;
        let mut made = Stack::new(block, 1);
        made.levels[0] = power;
        Some(made)
    }

    /// Returns true if a slot changed.
    pub fn tick(&mut self, seconds: f32) -> bool {
        let has_work = (0..INGREDIENT).any(|bottle| self.brewed(bottle).is_some());
        if !has_work {
            self.spent = 0.0;
            return false;
        }
        let mut changed = false;
        if self.fuel == 0 {
            if self.slots[FUEL].count == 0 {
                self.spent = 0.0;
                return false;
            }
            take(&mut self.slots[FUEL], 1);
            self.fuel = USES_OF_FUEL;
            changed = true;
        }
        self.spent += seconds;
        if self.spent >= SECONDS_TO_BREW {
            self.spent = 0.0;
            self.fuel -= 1;
            for bottle in 0..INGREDIENT {
                if let Some(made) = self.brewed(bottle) {
                    self.slots[bottle] = made;
                }
            }
            take(&mut self.slots[INGREDIENT], 1);
            changed = true;
        }
        changed
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        self.slots.to_vec().write(out);
        self.fuel.write(out);
        self.spent.write(out);
    }

    pub fn read(input: &mut &[u8]) -> Option<Self> {
        let slots: Vec<Stack> = Wire::read(input)?;
        Some(Self {
            slots: slots.try_into().ok()?,
            fuel: Wire::read(input)?,
            spent: Wire::read(input)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_bottles_brew_at_once_and_survive_a_save() {
        let mut stand = Stand::default();
        stand.slots[0] = Stack::new(Block::WaterBottle, 1);
        stand.slots[2] = Stack::new(Block::WaterBottle, 1);
        stand.slots[INGREDIENT] = Stack::new(Block::NetherWart, 2);
        stand.tick(30.0);
        assert_eq!(stand.progress(), (0, 0), "nothing burns");
        stand.slots[FUEL] = Stack::new(Block::BlazePowder, 1);
        for _ in 0..15 * 20 {
            stand.tick(0.05);
        }
        let mut bytes = Vec::new();
        stand.write(&mut bytes);
        let mut stand = Stand::read(&mut bytes.as_slice()).unwrap();
        for _ in 0..30 * 20 {
            stand.tick(0.05);
        }
        let blocks = stand.slots.clone().map(|slot| (slot.block, slot.count));
        let awkward = (Block::AwkwardPotion, 1);
        let air = (Block::Air, 0);
        let wart = (Block::NetherWart, 1);
        assert_eq!(blocks, [awkward, air, awkward, wart, air]);
        assert_eq!(stand.progress(), (242, 0));
    }
}
