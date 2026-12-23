//! What a player carries, the crafting grid, and the furnace or chest they look
//! into. Clicks do what they do in Minecraft.

use glam::IVec3;
use protocol::{
    ARMOR_START, CARRIED_SLOT, CHEST_SLOTS, CHEST_START, Click, FORGED_SLOTS, FURNACE_START,
    Forged, GRID_START, HAND_SLOTS, INVENTORY_SLOTS, OFF_HAND, RESULT_SLOT, SHOWN_SLOTS, Stack,
    forge,
};
use world::{Block, Power};

use crate::{
    furnaces::{FUEL, INPUT, OUTPUT},
    stands,
};

/// The first ones of a chest, for the rest it works the same.
pub const HOPPER_SLOTS: usize = 5;
pub const DISPENSER_SLOTS: usize = 9;
pub const EMPTY: Stack = Stack::new(Block::Air, 0);

/// The screen that is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Window {
    /// With a grid of 2 x 2.
    Inventory,
    /// With the whole grid.
    Table,
    Furnace(IVec3),
    /// And the one next to it.
    Chest(IVec3, Option<IVec3>),
    /// Of a shulker.
    Box(IVec3),
    Hopper(IVec3),
    /// Or a dropper.
    Dispenser(IVec3),
    /// With this villager.
    Trade(u32),
    /// The table there.
    Enchant(IVec3),
    Beacon(IVec3),
    Anvil(IVec3),
    Stand(IVec3),
}

impl Window {
    /// The chests, or the box, that are shown.
    pub fn chests(self) -> impl Iterator<Item = IVec3> {
        let (first, second) = match self {
            Self::Chest(first, second) => (Some(first), second),
            Self::Box(place) | Self::Hopper(place) | Self::Dispenser(place) => (Some(place), None),
            _ => (None, None),
        };
        first.into_iter().chain(second)
    }
}

pub struct Pockets {
    /// The inventory, the grid, its result, what the mouse carries, and a copy
    /// of what is in the open furnace or chest.
    slots: Vec<Stack>,
    pub window: Window,
    /// What they can pay on an anvil, and what they just paid.
    pub levels: u32,
    pub paid: u32,
    /// For what is on the anvil. None to keep the one it has.
    new_name: Option<String>,
}

impl Pockets {
    pub fn new(mut inventory: Vec<Stack>) -> Self {
        // The armor is saved after the rest.
        let armor = inventory.split_off(INVENTORY_SLOTS.min(inventory.len()));
        inventory.resize(ARMOR_START, EMPTY);
        inventory.extend(armor);
        inventory.resize(SHOWN_SLOTS, EMPTY);
        Self {
            slots: inventory,
            window: Window::Inventory,
            levels: 0,
            paid: 0,
            new_name: None,
        }
    }

    /// All slots, as the client shows them.
    pub fn shown(&self) -> Vec<Stack> {
        self.slots.clone()
    }

    /// Without the crafting grid: what is on it goes back in the inventory.
    pub fn saved(&self) -> Vec<Stack> {
        let mut closed = Self {
            slots: self.shown(),
            window: self.window,
            levels: 0,
            paid: 0,
            new_name: None,
        };
        closed.close();
        closed.slots.drain(INVENTORY_SLOTS..ARMOR_START);
        closed.slots
    }

    /// Everything in the inventory, the armor and the other hand, which are left empty.
    pub fn empty(&mut self) -> Vec<Stack> {
        let mut stacks = self.slots[..INVENTORY_SLOTS].to_vec();
        stacks.extend_from_slice(&self.slots[ARMOR_START..SHOWN_SLOTS]);
        self.slots[..INVENTORY_SLOTS].fill(EMPTY);
        self.slots[ARMOR_START..SHOWN_SLOTS].fill(EMPTY);
        stacks.retain(|stack| stack.count > 0);
        stacks
    }

    pub fn furnace(&self) -> [Stack; 3] {
        std::array::from_fn(|i| self.slots[FURNACE_START + i].clone())
    }

    pub fn show_furnace(&mut self, slots: &[Stack; 3]) {
        self.slots[FURNACE_START..CHEST_START].clone_from_slice(slots);
    }

    pub fn chest(&self) -> &[Stack] {
        &self.slots[CHEST_START..ARMOR_START]
    }

    pub fn show_chest(&mut self, stacks: &[Stack]) {
        self.slots[CHEST_START..CHEST_START + stacks.len()].clone_from_slice(stacks);
    }

    fn chest_slots(&self) -> usize {
        match self.window {
            Window::Hopper(_) => HOPPER_SLOTS,
            Window::Dispenser(_) => DISPENSER_SLOTS,
            window => window.chests().count() * CHEST_SLOTS,
        }
    }

    /// From head to feet. Air for what isn't there.
    pub fn armor(&self) -> [Block; 4] {
        std::array::from_fn(|i| self.slots[ARMOR_START + i].block)
    }

    /// Exchanges the armor in a slot with the one on the body.
    pub fn wear(&mut self, slot: u8) {
        if let Some(place) = self.block(slot).and_then(armor_slot) {
            self.slots.swap(slot as usize, place);
        }
    }

    /// Returns what didn't fit in the inventory.
    pub fn close(&mut self) -> Vec<Stack> {
        self.window = Window::Inventory;
        self.slots[FURNACE_START..ARMOR_START].fill(EMPTY);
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

    /// A slot of the inventory, or the other hand.
    fn slot(&mut self, slot: u8) -> Option<&mut Stack> {
        let is_there = (slot as usize) < INVENTORY_SLOTS || slot as usize == OFF_HAND;
        is_there.then(|| &mut self.slots[slot as usize])
    }

    pub fn swap_hands(&mut self, selected: u8) {
        self.slots.swap(selected as usize, OFF_HAND);
    }

    /// The block in a slot of the inventory or in the other hand, if there is one.
    pub fn block(&self, slot: u8) -> Option<Block> {
        let slot = self.stack(slot);
        (slot.count > 0).then_some(slot.block)
    }

    /// The first slot with this, the other hand first.
    pub fn find(&self, block: Block) -> Option<u8> {
        let mut slots = [OFF_HAND as u8].into_iter().chain(0..INVENTORY_SLOTS as u8);
        slots.find(|slot| self.block(*slot) == Some(block))
    }

    /// Takes this from the inventory, wherever it is. Returns false, and takes
    /// nothing, if there isn't enough.
    pub fn pay(&mut self, price: &Stack) -> bool {
        let is_same = |slot: &&mut Stack| slot.block == price.block;
        let slots = || 0..INVENTORY_SLOTS;
        let have: u32 = self.slots[slots()]
            .iter()
            .filter(|slot| slot.block == price.block)
            .map(|slot| slot.count)
            .sum();
        if have < price.count {
            return false;
        }
        let mut left = price.count;
        for slot in self.slots[slots()].iter_mut().filter(is_same) {
            left -= take(slot, left).count;
        }
        true
    }

    /// Removes one from a slot of the inventory.
    pub fn take_one(&mut self, slot: u8) -> Stack {
        match self.block(slot) {
            Some(_) => take(&mut self.slots[slot as usize], 1),
            None => EMPTY,
        }
    }

    pub fn stack(&self, slot: u8) -> &Stack {
        let is_there = (slot as usize) < INVENTORY_SLOTS || slot as usize == OFF_HAND;
        let slot = self.slots.get(slot as usize).filter(|_| is_there);
        static NOTHING: Stack = EMPTY;
        slot.unwrap_or(&NOTHING)
    }

    /// Replaces what is in a slot of the inventory.
    pub fn replace(&mut self, slot: u8, stack: Stack) {
        if let Some(place) = self.slot(slot) {
            *place = stack;
        }
    }

    /// Uses a tool. `luck` is any number. Returns whether it broke.
    pub fn wear_down(&mut self, slot: u8, uses: u16, luck: u32) -> bool {
        self.slot(slot)
            .is_some_and(|slot| wear_down(slot, uses, luck))
    }

    /// Every piece on the body. Returns whether one broke.
    pub fn wear_armor_down(&mut self, uses: u16, luck: u32) -> bool {
        let mut has_broken = false;
        for piece in &mut self.slots[ARMOR_START..ARMOR_START + 4] {
            // Wings only wear out in the air.
            has_broken |= piece.block != Block::Elytra && wear_down(piece, uses, luck);
        }
        has_broken
    }

    /// What they wear on their back.
    pub fn wings(&self) -> Option<&Stack> {
        Some(&self.slots[ARMOR_START + 1]).filter(|slot| slot.can_glide())
    }

    /// For a second in the air.
    pub fn wear_wings_down(&mut self) {
        self.slots[ARMOR_START + 1].wear += 1;
    }

    /// The sum of the levels of a power on the body.
    pub fn armor_level(&self, power: Power) -> u8 {
        let pieces = &self.slots[ARMOR_START..ARMOR_START + 4];
        pieces.iter().map(|piece| piece.level(power)).sum()
    }

    /// Repairs what is held or worn with experience. Returns what is left of it.
    pub fn mend(&mut self, selected: u8, mut points: u32) -> u32 {
        const USES_PER_POINT: u32 = 2;
        let worn = ARMOR_START..ARMOR_START + 4;
        for slot in [selected as usize].into_iter().chain(worn) {
            let Some(stack) = self.slots.get_mut(slot) else {
                continue;
            };
            if stack.level(Power::Mending) == 0 {
                continue;
            }
            let used = points.min((stack.wear as u32).div_ceil(USES_PER_POINT));
            stack.wear = stack.wear.saturating_sub((used * USES_PER_POINT) as u16);
            points -= used;
        }
        points
    }

    /// For what is alone in its slot: an empty bucket after a full one.
    pub fn turn_into(&mut self, slot: u8, block: Block) {
        if self.block(slot).is_some() {
            self.slots[slot as usize] = Stack::new(block, 1);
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

    /// Out of nothing. Takes the place of what the mouse carries.
    pub fn pick(&mut self, block: Block, click: &Click) {
        let all = Stack::new(block, block.most_in_slot());
        match click {
            Click::Left {} => self.slots[CARRIED_SLOT] = all,
            Click::Right {} => self.slots[CARRIED_SLOT] = Stack::new(block, 1),
            Click::Shift {} => _ = self.give(all),
        }
    }

    /// Returns what is thrown on the ground.
    pub fn click(&mut self, slot: u8, click: &Click) -> Stack {
        let slot = slot as usize;
        let mut thrown = EMPTY;
        let on_anvil = self.slots[FORGED_SLOTS[0]].clone();
        match slot {
            RESULT_SLOT => self.take_result(click),
            _ if slot == FURNACE_START + OUTPUT && self.can_use(slot) => self.take_output(click),
            _ if slot < SHOWN_SLOTS && self.can_use(slot) => match click {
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
        if self.slots[FORGED_SLOTS[0]] != on_anvil {
            self.new_name = None;
        }
        self.update_result();
        thrown
    }

    pub fn rename(&mut self, text: &str) {
        self.new_name = Some(protocol::stack_name(text));
        self.update_result();
    }

    /// A box in a box could hold everything.
    fn is_refused(&self, block: Block) -> bool {
        matches!(self.window, Window::Box(_)) && block == Block::ShulkerBox
    }

    fn can_use(&self, slot: usize) -> bool {
        match slot {
            0..GRID_START => true,
            GRID_START..RESULT_SLOT => {
                let cell = slot - GRID_START;
                match self.window {
                    Window::Table => true,
                    Window::Anvil(_) => FORGED_SLOTS.contains(&slot),
                    Window::Inventory => cell % 3 < 2 && cell / 3 < 2,
                    Window::Furnace(_)
                    | Window::Chest(..)
                    | Window::Box(_)
                    | Window::Hopper(_)
                    | Window::Dispenser(_)
                    | Window::Trade(_)
                    | Window::Stand(_)
                    | Window::Enchant(_)
                    | Window::Beacon(_) => false,
                }
            }
            OFF_HAND => self.window == Window::Inventory,
            ARMOR_START.. => {
                let carried = &self.slots[CARRIED_SLOT];
                let fits = carried.count == 0 || armor_slot(carried.block) == Some(slot);
                self.window == Window::Inventory && fits
            }
            CHEST_START.. if matches!(self.window, Window::Stand(_)) => {
                let (slot, carried) = (slot - CHEST_START, &self.slots[CARRIED_SLOT]);
                slot < stands::SLOTS && (carried.count == 0 || stands::fits(slot, carried.block))
            }
            CHEST_START.. => {
                let is_refused = self.is_refused(self.slots[CARRIED_SLOT].block);
                slot - CHEST_START < self.chest_slots() && !is_refused
            }
            FURNACE_START.. => {
                // Only what burns can be put with the fuel.
                let carried = &self.slots[CARRIED_SLOT];
                let fits = slot != FURNACE_START + FUEL
                    || carried.count == 0
                    || carried.block.seconds_of_fire().is_some();
                matches!(self.window, Window::Furnace(_)) && fits
            }
            _ => false,
        }
    }

    fn left_click(&mut self, slot: usize) {
        let mut carried = std::mem::replace(&mut self.slots[CARRIED_SLOT], EMPTY);
        let slot = &mut self.slots[slot];
        if carried.count == 0 || !pour(&mut carried, slot, u32::MAX) {
            std::mem::swap(slot, &mut carried);
        }
        self.slots[CARRIED_SLOT] = carried;
    }

    fn right_click(&mut self, slot: usize) {
        let mut carried = std::mem::replace(&mut self.slots[CARRIED_SLOT], EMPTY);
        let slot = &mut self.slots[slot];
        if carried.count == 0 {
            carried = take(slot, slot.count.div_ceil(2));
        } else if !pour(&mut carried, slot, 1) {
            std::mem::swap(slot, &mut carried);
        }
        self.slots[CARRIED_SLOT] = carried;
    }

    /// Nothing can be put there.
    fn take_output(&mut self, click: &Click) {
        let slot = FURNACE_START + OUTPUT;
        if matches!(click, Click::Shift {}) {
            return self.shift_click(slot);
        }
        let mut output = std::mem::replace(&mut self.slots[slot], EMPTY);
        pour(&mut output, &mut self.slots[CARRIED_SLOT], u32::MAX);
        self.slots[slot] = output;
    }

    /// Between the hand and the rest of the inventory, or in and out of the
    /// open screen.
    fn shift_click(&mut self, slot: usize) {
        let block = self.slots[slot].block;
        let in_furnace = |i| FURNACE_START + i..FURNACE_START + i + 1;
        let range = match slot {
            0..INVENTORY_SLOTS if matches!(self.window, Window::Furnace(_)) => {
                if block.smelts_to().is_some() {
                    in_furnace(INPUT)
                } else if block.seconds_of_fire().is_some() {
                    in_furnace(FUEL)
                } else {
                    return;
                }
            }
            0..INVENTORY_SLOTS if matches!(self.window, Window::Stand(_)) => {
                // Powder is fuel first.
                let has_fuel = self.slots[CHEST_START + stands::FUEL].count > 0;
                let mut slots = (0..stands::SLOTS).rev();
                let place = slots.find(|slot| {
                    let is_used = *slot == stands::FUEL && has_fuel;
                    stands::fits(*slot, block) && !is_used
                });
                match place {
                    None => return,
                    Some(0..stands::INGREDIENT) => CHEST_START..CHEST_START + stands::INGREDIENT,
                    Some(slot) => CHEST_START + slot..CHEST_START + slot + 1,
                }
            }
            0..INVENTORY_SLOTS if self.is_refused(block) => return,
            0..INVENTORY_SLOTS if self.chest_slots() > 0 => {
                CHEST_START..CHEST_START + self.chest_slots()
            }
            0..INVENTORY_SLOTS
                if self.window == Window::Inventory
                    && armor_slot(block).is_some_and(|slot| self.slots[slot].count == 0) =>
            {
                return self.wear(slot as u8);
            }
            0..INVENTORY_SLOTS
                if block == Block::Shield
                    && self.window == Window::Inventory
                    && self.slots[OFF_HAND].count == 0 =>
            {
                return self.swap_hands(slot as u8);
            }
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
        if self
            .forged()
            .is_some_and(|forged| forged.price > self.levels)
        {
            return;
        }
        if !matches!(click, Click::Shift {}) {
            let carried = &self.slots[CARRIED_SLOT];
            let is_same = carried.block == result.block
                && carried.name == result.name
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

    fn forged(&self) -> Option<Forged> {
        let [first, second] = FORGED_SLOTS.map(|slot| &self.slots[slot]);
        let name = self.new_name.as_ref().unwrap_or(&first.name);
        matches!(self.window, Window::Anvil(_))
            .then(|| forge(first, second, name))
            .flatten()
    }

    fn use_grid(&mut self) {
        if let Some(forged) = self.forged() {
            let [first, second] = FORGED_SLOTS;
            self.slots[first] = EMPTY;
            self.new_name = None;
            take(&mut self.slots[second], forged.used);
            self.levels = self.levels.saturating_sub(forged.price);
            self.paid += forged.price;
            return self.update_result();
        }
        for slot in &mut self.slots[GRID_START..RESULT_SLOT] {
            if slot.block == Block::MilkBucket {
                *slot = Stack::new(Block::Bucket, 1);
            } else if slot.block == Block::HoneyBottle {
                *slot = Stack::new(Block::GlassBottle, 1);
            } else {
                take(slot, 1);
            }
        }
        self.update_result();
    }

    fn update_result(&mut self) {
        if matches!(self.window, Window::Anvil(_)) {
            let forged = self.forged();
            self.slots[RESULT_SLOT] = forged.map_or(EMPTY, |forged| forged.made);
            return;
        }
        let grid = std::array::from_fn(|i| self.slots[GRID_START + i].block);
        self.slots[RESULT_SLOT] =
            world::crafted(&grid).map_or(EMPTY, |(block, count)| Stack::new(block, count));
    }
}

pub fn wear_down(stack: &mut Stack, uses: u16, luck: u32) -> bool {
    let Some(most) = stack.block.durability().filter(|_| stack.count > 0) else {
        return false;
    };
    // Half of the time with the first level, a third with the second.
    let resists = !luck.is_multiple_of(stack.level(Power::Unbreaking) as u32 + 1);
    if resists {
        return false;
    }
    stack.wear += uses;
    let is_broken = stack.wear >= most;
    if is_broken {
        *stack = EMPTY;
    }
    is_broken
}

fn armor_slot(block: Block) -> Option<usize> {
    if block == Block::Elytra {
        return Some(ARMOR_START + 1);
    }
    block.armor().map(|(_, place)| ARMOR_START + place)
}

/// Moves up to `most` things. Returns false if they can't be together, or if
/// the slot is full.
pub fn pour(from: &mut Stack, to: &mut Stack, most: u32) -> bool {
    let is_other = to.block != from.block || to.name != from.name;
    if from.count == 0 || to.count > 0 && is_other {
        return false;
    }
    let room = from.block.most_in_slot().saturating_sub(to.count);
    let moved = take(from, room.min(most));
    if moved.count > 0 {
        let count = to.count + moved.count;
        *to = Stack { count, ..moved };
    }
    moved.count > 0
}

pub fn take(slot: &mut Stack, most: u32) -> Stack {
    let count = slot.count.min(most);
    if count == 0 {
        return EMPTY;
    }
    let taken = Stack {
        count,
        ..slot.clone()
    };
    slot.count -= count;
    if slot.count == 0 {
        *slot = EMPTY;
    }
    taken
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
        let stack = |(block, count): &(Block, u32)| Stack::new(*block, *count);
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
    fn an_anvil_takes_levels_once() {
        let worn = Stack {
            wear: 100,
            ..Stack::new(Block::IronPickaxe, 1)
        };
        let mut pockets = Pockets::new(vec![worn.clone(), Stack::new(Block::IronIngot, 5)]);
        pockets.window = Window::Anvil(IVec3::ZERO);
        for (from, to) in [(0, FORGED_SLOTS[0]), (1, FORGED_SLOTS[1])] {
            pockets.click(from, &Click::Left {});
            pockets.click(to as u8, &Click::Left {});
        }
        let result = RESULT_SLOT as u8;
        pockets.levels = 1;
        pockets.click(result, &Click::Shift {});
        assert_eq!((pockets.paid, pockets.block(0)), (0, None), "too poor");
        pockets.levels = 7;
        pockets.click(result, &Click::Shift {});
        pockets.click(result, &Click::Shift {});
        assert_eq!((pockets.paid, pockets.levels), (2, 5));
        assert_eq!(pockets.stack(0), &Stack::new(Block::IronPickaxe, 1));
        assert!(pockets.close().is_empty());
        assert_eq!(pockets.stack(1).count, 3);

        // Named ones stay together, away from the others.
        let mut pockets = Pockets::new(vec![Stack::new(Block::Dirt, 9)]);
        pockets.window = Window::Anvil(IVec3::ZERO);
        pockets.levels = 7;
        let first = FORGED_SLOTS[0] as u8;
        pockets.click(0, &Click::Right {});
        pockets.click(first, &Click::Left {});
        pockets.rename("Floor");
        pockets.click(result, &Click::Shift {});
        assert_eq!((pockets.stack(0).count, pockets.stack(1).count), (4, 5));
        assert_eq!((pockets.stack(1).name.as_str(), pockets.paid), ("Floor", 1));
        // The name was for that one only.
        pockets.click(0, &Click::Left {});
        pockets.click(first, &Click::Left {});
        pockets.click(result, &Click::Shift {});
        assert_eq!(pockets.paid, 1);
    }

    #[test]
    fn tools_wear_out_and_keep_their_wear() {
        let mut pockets = with(&[(Block::WoodPickaxe, 1), (Block::Dirt, 5)]);
        assert!(!pockets.wear_down(0, 1, 0) && !pockets.wear_down(1, 1, 0));
        pockets.slots[0].levels = [2, 1, 0, 0, 0, 0, 0, 0];
        assert!(!pockets.wear_down(0, 1, 1), "it resists half of the time");
        pockets.click(0, &LEFT);
        pockets.click(7, &LEFT);
        assert_eq!(pockets.stack(7).wear, 1);
        assert_eq!(pockets.stack(7).level(Power::Efficiency), 2);
        let taken = pockets.take_one(7);
        assert_eq!((taken.wear, taken.levels), (1, [2, 1, 0, 0, 0, 0, 0, 0]));
        assert_eq!(pockets.give(taken).count, 0);
        let broken = (0..100).filter(|_| pockets.wear_down(0, 1, 0)).count();
        assert_eq!(broken, 1);
        assert_eq!(pockets.block(0), None);
        assert_eq!(pockets.stack(1).count, 5);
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
        pockets.window = Window::Table;
        pockets.click(GRID + 4, &RIGHT);
        pockets.click(GRID + 7, &RIGHT);
        pockets.click(1, &LEFT);
        pockets.click(0, &LEFT);
        for cell in 0..3 {
            pockets.click(GRID + cell, &RIGHT);
        }
        assert_eq!(at(&pockets, RESULT_SLOT), (Block::WoodPickaxe, 1));
        assert_eq!(pockets.saved().len(), INVENTORY_SLOTS + 5);
        assert!(pockets.close().is_empty());
        assert_eq!(total(&pockets, Block::Planks), 6);
        assert_eq!(total(&pockets, Block::Stick), 4);
        assert_eq!(at(&pockets, RESULT_SLOT).1, 0);
    }

    #[test]
    fn a_furnace_takes_only_what_fits() {
        let mut pockets = with(&[(Block::Sand, 5), (Block::Coal, 3), (Block::Dirt, 1)]);
        let furnace = FURNACE_START as u8;
        pockets.click(0, &SHIFT);
        assert_eq!(at(&pockets, HAND_SLOTS), (Block::Sand, 5), "no furnace");
        pockets.window = Window::Furnace(IVec3::ZERO);
        for slot in [HAND_SLOTS as u8, 1, 2] {
            pockets.click(slot, &SHIFT);
        }
        assert_eq!(at(&pockets, FURNACE_START + INPUT), (Block::Sand, 5));
        assert_eq!(at(&pockets, FURNACE_START + FUEL), (Block::Coal, 3));
        pockets.click(2, &LEFT);
        pockets.click(furnace + 1, &LEFT);
        pockets.click(furnace + 2, &LEFT);
        assert_eq!(at(&pockets, CARRIED_SLOT), (Block::Dirt, 1));
        pockets.click(2, &LEFT);
        pockets.slots[FURNACE_START + OUTPUT] = Stack::new(Block::Glass, 2);
        pockets.click(furnace + 2, &LEFT);
        assert_eq!(at(&pockets, CARRIED_SLOT), (Block::Glass, 2));
    }

    #[test]
    fn armor_only_goes_where_it_fits() {
        let mut pockets = with(&[
            (Block::IronHelmet, 1),
            (Block::DiamondHelmet, 1),
            (Block::GoldBoots, 1),
            (Block::Shield, 1),
        ]);
        pockets.click(3, &SHIFT);
        assert_eq!(at(&pockets, OFF_HAND), (Block::Shield, 1));
        let armor = ARMOR_START as u8;
        pockets.click(0, &SHIFT);
        assert_eq!(pockets.armor()[0], Block::IronHelmet);
        pockets.wear(1);
        assert_eq!(at(&pockets, 1), (Block::IronHelmet, 1));
        pockets.click(2, &LEFT);
        pockets.click(armor + 1, &LEFT);
        assert_eq!(pockets.armor()[1], Block::Air, "boots on the chest");
        pockets.click(armor + 3, &LEFT);
        let worn = pockets.armor();
        assert_eq!(worn[3], Block::GoldBoots);
        let mut pockets = Pockets::new(pockets.saved());
        assert_eq!(pockets.armor(), worn, "not saved");
        assert_eq!(pockets.block(OFF_HAND as u8), Some(Block::Shield));
        pockets.click(armor, &SHIFT);
        assert_eq!(at(&pockets, 0), (Block::DiamondHelmet, 1));
        assert_eq!(pockets.armor()[0], Block::Air);
    }

    /// Whatever is clicked, things are neither lost nor copied.
    #[test]
    fn random_clicks_keep_the_count() {
        let mut pockets = with(&[(Block::Sand, 64), (Block::Dirt, 40), (Block::IronAxe, 1)]);
        pockets.window = Window::Table;
        let mut random = 1u32;
        let mut thrown = 0;
        for _ in 0..20_000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let slot = (random >> 8) as u8;
            if random >> 26 == 1 {
                pockets.rename(["", "Bob"][slot as usize / 3 % 2]);
                pockets.levels = 100;
                pockets.window = [
                    Window::Table,
                    Window::Anvil(IVec3::ZERO),
                    Window::Furnace(IVec3::ZERO),
                    Window::Chest(IVec3::ZERO, None),
                    Window::Chest(IVec3::ZERO, Some(IVec3::X)),
                ][slot as usize % 3];
            }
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
        while pockets.give(Stack::new(block, count)).count == 0 {}
        assert_eq!(pockets.give(Stack::new(block, count)).count, 64);
    }
}
