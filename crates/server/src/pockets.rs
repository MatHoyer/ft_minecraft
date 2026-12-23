//! What a player carries, and the crafting grid. Clicks do what they do in
//! Minecraft.

use protocol::{
    CARRIED_SLOT, Click, GRID_START, HAND_SLOTS, INVENTORY_SLOTS, RESULT_SLOT, SHOWN_SLOTS, Stack,
};
use world::{Block, Recipe};

pub const EMPTY: Stack = Stack {
    block: Block::Air,
    count: 0,
};

pub struct Pockets {
    /// The inventory, the grid, its result, and what the mouse carries.
    slots: Vec<Stack>,
    /// At a crafting table: the whole grid can be used, not just 2 x 2.
    has_table: bool,
}

impl Pockets {
    pub fn new(mut inventory: Vec<Stack>) -> Self {
        inventory.truncate(INVENTORY_SLOTS);
        inventory.resize(SHOWN_SLOTS, EMPTY);
        Self {
            slots: inventory,
            has_table: false,
        }
    }

    /// All slots, as the client shows them.
    pub fn shown(&self) -> Vec<Stack> {
        self.slots.clone()
    }

    /// Without the crafting grid: what is on it goes back in the inventory.
    pub fn saved(&self) -> Vec<Stack> {
        let mut closed = Self::new(self.shown());
        closed.slots.clone_from(&self.slots);
        closed.close();
        closed.slots.truncate(INVENTORY_SLOTS);
        closed.slots
    }

    pub fn open_table(&mut self) {
        self.has_table = true;
    }

    /// Returns what didn't fit in the inventory.
    pub fn close(&mut self) -> Vec<Stack> {
        self.has_table = false;
        let mut refused = Vec::new();
        for slot in (GRID_START..RESULT_SLOT).chain([CARRIED_SLOT]) {
            let stack = std::mem::replace(&mut self.slots[slot], EMPTY);
            let left = self.give(stack);
            if left.count > 0 {
                refused.push(left);
            }
        }
        self.update_result();
        refused
    }

    /// The block in a slot of the inventory, if there is one.
    pub fn block(&self, slot: u8) -> Option<Block> {
        let slot = self.slots[..INVENTORY_SLOTS].get(slot as usize)?;
        (slot.count > 0).then_some(slot.block)
    }

    /// Removes one from a slot of the inventory.
    pub fn take_one(&mut self, slot: u8) {
        if self.block(slot).is_some() {
            take(&mut self.slots[slot as usize], 1);
        }
    }

    /// Returns what didn't fit.
    pub fn give(&mut self, stack: Stack) -> Stack {
        self.put(stack, 0..INVENTORY_SLOTS)
    }

    /// First with the same things, then in the first empty slot.
    fn put(&mut self, mut stack: Stack, range: std::ops::Range<usize>) -> Stack {
        for wants_same in [true, false] {
            for slot in &mut self.slots[range.clone()] {
                if wants_same == (slot.count > 0) {
                    pour(&mut stack, slot, u32::MAX);
                }
            }
        }
        stack
    }

    /// Returns what is thrown on the ground.
    pub fn click(&mut self, slot: u8, click: &Click) -> Stack {
        let slot = slot as usize;
        let mut thrown = EMPTY;
        match slot {
            RESULT_SLOT => self.take_result(click),
            _ if slot < RESULT_SLOT && self.can_use(slot) => match click {
                Click::Left {} => self.left_click(slot),
                Click::Right {} => self.right_click(slot),
                Click::Shift {} => self.shift_click(slot),
            },
            _ if slot >= SHOWN_SLOTS => {
                let all = matches!(click, Click::Left {});
                let count = if all { u32::MAX } else { 1 };
                thrown = take(&mut self.slots[CARRIED_SLOT], count);
            }
            _ => {}
        }
        self.update_result();
        thrown
    }

    fn can_use(&self, slot: usize) -> bool {
        match slot.checked_sub(GRID_START) {
            Some(cell) => self.has_table || cell % 3 < 2 && cell / 3 < 2,
            None => true,
        }
    }

    fn left_click(&mut self, slot: usize) {
        let (slots, carried) = self.slots.split_at_mut(CARRIED_SLOT);
        let (slot, carried) = (&mut slots[slot], &mut carried[0]);
        if carried.count == 0 || !pour(carried, slot, u32::MAX) {
            std::mem::swap(slot, carried);
        }
    }

    fn right_click(&mut self, slot: usize) {
        let (slots, carried) = self.slots.split_at_mut(CARRIED_SLOT);
        let (slot, carried) = (&mut slots[slot], &mut carried[0]);
        if carried.count == 0 {
            *carried = take(slot, slot.count.div_ceil(2));
        } else if !pour(carried, slot, 1) {
            std::mem::swap(slot, carried);
        }
    }

    /// Between the hand and the rest of the inventory, or out of the grid.
    fn shift_click(&mut self, slot: usize) {
        let range = match slot {
            0..HAND_SLOTS => HAND_SLOTS..INVENTORY_SLOTS,
            HAND_SLOTS..INVENTORY_SLOTS => 0..HAND_SLOTS,
            _ => 0..INVENTORY_SLOTS,
        };
        let stack = std::mem::replace(&mut self.slots[slot], EMPTY);
        self.slots[slot] = self.put(stack, range);
    }

    fn take_result(&mut self, click: &Click) {
        let result = self.slots[RESULT_SLOT].clone();
        if result.count == 0 {
            return;
        }
        if !matches!(click, Click::Shift {}) {
            let carried = &self.slots[CARRIED_SLOT];
            let is_same = carried.block == result.block
                && carried.count + result.count <= result.block.most_in_slot();
            if carried.count == 0 || is_same {
                let count = carried.count + result.count;
                self.slots[CARRIED_SLOT] = Stack { count, ..result };
                self.use_grid();
            }
            return;
        }
        // As many as possible.
        while self.slots[RESULT_SLOT].block == result.block {
            let before = self.slots.clone();
            if self.give(result.clone()).count > 0 {
                self.slots = before;
                return;
            }
            self.use_grid();
        }
    }

    fn use_grid(&mut self) {
        for slot in &mut self.slots[GRID_START..RESULT_SLOT] {
            take(slot, 1);
        }
        self.update_result();
    }

    fn update_result(&mut self) {
        let grid = std::array::from_fn(|i| self.slots[GRID_START + i].block);
        self.slots[RESULT_SLOT] = Recipe::find(&grid).map_or(EMPTY, |recipe| Stack {
            block: recipe.makes,
            count: recipe.count,
        });
    }
}

/// Moves up to `most` things. Returns false if they can't be together, or if
/// the slot is full.
fn pour(from: &mut Stack, to: &mut Stack, most: u32) -> bool {
    if from.count == 0 || to.count > 0 && to.block != from.block {
        return false;
    }
    let room = from.block.most_in_slot().saturating_sub(to.count);
    let moved = take(from, room.min(most));
    if moved.count > 0 {
        to.count += moved.count;
        to.block = moved.block;
    }
    moved.count > 0
}

fn take(slot: &mut Stack, most: u32) -> Stack {
    let count = slot.count.min(most);
    if count == 0 {
        return EMPTY;
    }
    let block = slot.block;
    slot.count -= count;
    if slot.count == 0 {
        *slot = EMPTY;
    }
    Stack { block, count }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: Click = Click::Left {};
    const RIGHT: Click = Click::Right {};
    const SHIFT: Click = Click::Shift {};
    const GRID: u8 = GRID_START as u8;
    const RESULT: u8 = RESULT_SLOT as u8;

    fn with(things: &[(Block, u32)]) -> Pockets {
        let stack = |(block, count): &(Block, u32)| Stack {
            block: *block,
            count: *count,
        };
        Pockets::new(things.iter().map(stack).collect())
    }

    fn at(pockets: &Pockets, slot: usize) -> (Block, u32) {
        (pockets.slots[slot].block, pockets.slots[slot].count)
    }

    fn total(pockets: &Pockets, block: Block) -> u32 {
        let slots = pockets.slots.iter().enumerate();
        let same = slots.filter(|(i, slot)| *i != RESULT_SLOT && slot.block == block);
        same.map(|(_, slot)| slot.count).sum()
    }

    #[test]
    fn clicks_move_split_and_swap() {
        let mut pockets = with(&[(Block::Dirt, 9), (Block::Sand, 3), (Block::Dirt, 60)]);
        pockets.click(0, &RIGHT);
        assert_eq!(at(&pockets, CARRIED_SLOT), (Block::Dirt, 5));
        pockets.click(5, &RIGHT);
        pockets.click(5, &RIGHT);
        assert_eq!(at(&pockets, 5), (Block::Dirt, 2));
        pockets.click(2, &LEFT);
        assert_eq!(at(&pockets, 2), (Block::Dirt, 63));
        pockets.click(1, &LEFT);
        assert_eq!(at(&pockets, CARRIED_SLOT), (Block::Sand, 3));
        pockets.click(0, &LEFT);
        assert_eq!(at(&pockets, 0), (Block::Sand, 3), "not swapped");
        assert_eq!(at(&pockets, CARRIED_SLOT), (Block::Dirt, 4));
        pockets.click(2, &SHIFT);
        assert_eq!(at(&pockets, 9), (Block::Dirt, 63));
    }

    #[test]
    fn from_a_log_to_a_pickaxe() {
        let mut pockets = with(&[(Block::OakLog, 2)]);
        pockets.click(0, &LEFT);
        pockets.click(GRID, &LEFT);
        assert_eq!(at(&pockets, RESULT_SLOT), (Block::Planks, 4));
        pockets.click(RESULT, &SHIFT);
        assert_eq!(total(&pockets, Block::Planks), 8);
        assert_eq!(at(&pockets, RESULT_SLOT).1, 0);

        // Two sticks high, then three planks wide: only at a table.
        pockets.click(0, &LEFT);
        pockets.click(GRID, &RIGHT);
        pockets.click(GRID + 3, &RIGHT);
        pockets.click(RESULT, &LEFT);
        assert_eq!(total(&pockets, Block::Stick), 0, "hands were full");
        pockets.click(0, &LEFT);
        pockets.click(RESULT, &LEFT);
        assert_eq!(at(&pockets, CARRIED_SLOT), (Block::Stick, 4));
        pockets.click(GRID + 8, &RIGHT);
        assert_eq!(at(&pockets, GRID_START + 8).1, 0, "not without a table");
        pockets.open_table();
        pockets.click(GRID + 4, &RIGHT);
        pockets.click(GRID + 7, &RIGHT);
        pockets.click(1, &LEFT);
        pockets.click(0, &LEFT);
        for cell in 0..3 {
            pockets.click(GRID + cell, &RIGHT);
        }
        assert_eq!(at(&pockets, RESULT_SLOT), (Block::WoodPickaxe, 1));
        assert_eq!(pockets.saved().len(), INVENTORY_SLOTS);
        assert!(pockets.close().is_empty());
        assert_eq!(total(&pockets, Block::Planks), 6);
        assert_eq!(total(&pockets, Block::Stick), 4);
        assert_eq!(at(&pockets, RESULT_SLOT).1, 0);
    }

    /// Whatever is clicked, things are neither lost nor copied.
    #[test]
    fn random_clicks_keep_the_count() {
        let mut pockets = with(&[(Block::Sand, 64), (Block::Dirt, 40), (Block::IronAxe, 1)]);
        pockets.open_table();
        let mut random = 1u32;
        let mut thrown = 0;
        for _ in 0..20_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let slot = (random >> 8) as u8;
            let click = [LEFT, RIGHT, SHIFT][(random >> 20) as usize % 3].clone();
            // Rarely outside, or everything would be thrown at once.
            if (slot as usize) < SHOWN_SLOTS || random >> 25 == 0 {
                thrown += pockets.click(slot, &click).count;
            }
            let held: u32 = [Block::Sand, Block::Dirt, Block::IronAxe]
                .map(|block| total(&pockets, block))
                .iter()
                .sum();
            assert_eq!(held + thrown, 105);
            let is_fine =
                |slot: &Stack| slot.count <= 64 && (slot.count > 0) == (slot.block != Block::Air);
            assert!(pockets.slots.iter().all(is_fine));
        }
        let (block, count) = (Block::Dirt, 64);
        while pockets.give(Stack { block, count }).count == 0 {}
        assert_eq!(pockets.give(Stack { block, count }).count, 64);
    }
}
