//! What is drawn over the world.

use protocol::{
    ARMOR_START, CARRIED_SLOT, CHEST_SLOTS, CHEST_START, EntityKind, FORGED_SLOTS, FURNACE_START,
    Forged, GRID_START, HAND_SLOTS, INVENTORY_SLOTS, MAX_HEALTH, OFF_HAND, OUTSIDE, Offer,
    RESULT_SLOT, SHOWN_SLOTS, SIGN_LETTERS, SIGN_LINES, Stack, forge,
};

use glam::DVec3;
use world::{Block, Effects, World};

use crate::{
    camera::Camera,
    creatures::Creatures,
    font,
    ui::{Ui, WHITE, text_width},
};

const SLOT: f32 = 20.0;
const DARK: [u8; 4] = [0, 0, 0, 130];
const GREEN: [u8; 4] = [140, 232, 84, 255];
const RED: [u8; 4] = [216, 96, 88, 255];

pub fn crosshair(ui: &mut Ui) {
    let (x, y) = ((ui.width / 2.0).floor(), (ui.height / 2.0).floor());
    ui.rectangle(x - 4.0, y, 9.0, 1.0, [255, 255, 255, 200]);
    ui.rectangle(x, y - 4.0, 1.0, 4.0, [255, 255, 255, 200]);
    ui.rectangle(x, y + 1.0, 1.0, 4.0, [255, 255, 255, 200]);
}

/// Above those who have one, unless a wall hides them.
pub fn names(ui: &mut Ui, camera: &Camera, world: &World, creatures: &Creatures) {
    const FURTHEST: f64 = 48.0;
    // Of animals and monsters.
    const FURTHEST_TAG: f64 = 12.0;
    for creature in creatures.0.values().filter(|c| !c.name().is_empty()) {
        let is_player = matches!(creature.kind, EntityKind::Player { .. });
        let furthest = if is_player { FURTHEST } else { FURTHEST_TAG };
        let place = creature.position + DVec3::Y * (creature.size().1 + 0.3);
        let line = place - camera.position;
        let distance = line.length();
        let is_seen = || {
            let look = line.normalize_or_zero();
            let wall = world.trace(camera.position, look, distance, Block::is_opaque);
            wall.is_none()
        };
        if distance < furthest
            && let Some(at) = camera.on_screen(place, ui.width / ui.height)
            && is_seen()
        {
            let x = (at.x + 1.0) / 2.0 * ui.width - text_width(creature.name()) / 2.0;
            let y = (1.0 - at.y) / 2.0 * ui.height - font::LETTER_HEIGHT as f32;
            ui.label(x.floor(), y.floor(), creature.name());
        }
    }
}

/// The screens with the inventory in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Window {
    /// With a small crafting grid.
    Inventory,
    /// With a big one.
    Table,
    /// The fire left and the work done, up to 255.
    Furnace {
        fire: u8,
        done: u8,
    },
    Chest {
        is_double: bool,
    },
    /// Of a shulker.
    Box,
    Barrel,
    Hopper,
    Dispenser,
    Dropper,
    /// Brewing: the fuel left and the work done, up to 255.
    Stand {
        fuel: u8,
        done: u8,
    },
    /// With a villager, see `offers`.
    Trade,
    /// See `anvil`.
    Anvil,
    /// Every block there is, from this row on.
    Creative {
        row: usize,
    },
}

const FUEL_SLOT: usize = FURNACE_START + 1;
const OUTPUT_SLOT: usize = FURNACE_START + 2;
const SHADOWS: [Block; 5] = [
    Block::IronHelmet,
    Block::IronChestplate,
    Block::IronLeggings,
    Block::IronBoots,
    Block::Shield,
];
const PANEL_WIDTH: f32 = HAND_SLOTS as f32 * SLOT + 15.0;

impl Window {
    /// How many more rows than the others it has.
    fn more_rows(self) -> f32 {
        match self {
            Self::Chest { is_double: true } => 3.0,
            _ => 0.0,
        }
    }

    fn height(self) -> f32 {
        (7.0 + self.more_rows()) * SLOT + 40.0
    }
}

/// The corner of the inventory screen, and of each slot in it.
fn places(ui: &Ui, window: Window) -> (f32, f32, Vec<(usize, f32, f32)>) {
    let left = ((ui.width - PANEL_WIDTH) / 2.0).floor();
    let top = ((ui.height - window.height()) / 2.0).floor();
    let size = match window {
        Window::Inventory => 2,
        Window::Table | Window::Anvil => 3,
        Window::Furnace { .. }
        | Window::Chest { .. }
        | Window::Box
        | Window::Barrel
        | Window::Hopper
        | Window::Dispenser
        | Window::Dropper
        | Window::Stand { .. }
        | Window::Trade
        | Window::Creative { .. } => 0,
    };
    // The small grid is in the middle of the place of the big one.
    let margin = (3 - size) as f32 * SLOT / 2.0;
    let place = |slot: usize| {
        let (column, row) = match slot {
            // Two by two, on the left, over the other hand.
            ARMOR_START.. if window == Window::Inventory => {
                let piece = slot - ARMOR_START;
                ((piece % 2) as f32, (piece / 2) as f32 - 0.1)
            }
            ARMOR_START.. => return None,
            CHEST_START..
                if matches!(window, Window::Chest { .. } | Window::Box | Window::Barrel) =>
            {
                let cell = slot - CHEST_START;
                if cell >= CHEST_SLOTS && window != (Window::Chest { is_double: true }) {
                    return None;
                }
                let row = (cell / HAND_SLOTS) as f32;
                ((cell % HAND_SLOTS) as f32, row - 0.1)
            }
            CHEST_START.. if matches!(window, Window::Stand { .. }) => {
                match slot - CHEST_START {
                    // Three bottles, then what goes in them, and the fuel.
                    bottle @ 0..3 => (3.0 + bottle as f32, 2.0),
                    3 => (4.0, 0.0),
                    4 => (1.0, 0.0),
                    _ => return None,
                }
            }
            // One row of 5, in the middle.
            CHEST_START.. if window == Window::Hopper && slot < CHEST_START + 5 => {
                (2.0 + (slot - CHEST_START) as f32, 1.0)
            }
            // Three by three.
            CHEST_START.. if matches!(window, Window::Dispenser | Window::Dropper) => {
                let cell = slot - CHEST_START;
                if cell >= 9 {
                    return None;
                }
                (3.0 + (cell % 3) as f32, (cell / 3) as f32)
            }
            CHEST_START.. => return None,
            FURNACE_START.. if !matches!(window, Window::Furnace { .. }) => return None,
            FURNACE_START => (3.0, 0.0),
            FUEL_SLOT => (3.0, 2.0),
            OUTPUT_SLOT => (6.5, 1.0),
            CARRIED_SLOT => return None,
            RESULT_SLOT if size == 0 => return None,
            RESULT_SLOT => (6.5, 1.0),
            GRID_START.. if window == Window::Anvil => {
                if !FORGED_SLOTS.contains(&slot) {
                    return None;
                }
                (1.0 + (slot - FORGED_SLOTS[0]) as f32, 1.0)
            }
            GRID_START.. => {
                let cell = slot - GRID_START;
                if cell % 3 >= size || cell / 3 >= size {
                    return None;
                }
                (2.0 + (cell % 3) as f32, (cell / 3) as f32)
            }
            // What can be held is at the bottom.
            0..HAND_SLOTS => (slot as f32, 6.6 + window.more_rows()),
            _ if matches!(window, Window::Creative { .. }) => return None,
            _ => (
                (slot % HAND_SLOTS) as f32,
                (slot / HAND_SLOTS) as f32 + 2.4 + window.more_rows(),
            ),
        };
        let shift = if (GRID_START..RESULT_SLOT).contains(&slot) {
            margin
        } else {
            0.0
        };
        let x = left + 8.0 + column * SLOT + shift;
        Some((slot, x.floor(), (top + 17.0 + row * SLOT + shift).floor()))
    };
    (left, top, (0..SHOWN_SLOTS).filter_map(place).collect())
}

/// The slot under the mouse. OUTSIDE next to the screen, None between slots.
pub fn slot_at(ui: &Ui, window: Window, (x, y): (f32, f32)) -> Option<u8> {
    let (left, top, places) = places(ui, window);
    let is_inside =
        (left..left + PANEL_WIDTH).contains(&x) && (top..top + window.height()).contains(&y);
    if !is_inside {
        return Some(OUTSIDE);
    }
    places
        .into_iter()
        .find(|(_, left, top)| is_in_slot((*left, *top), (x, y)))
        .map(|(slot, ..)| slot as u8)
}

fn is_in_slot((left, top): (f32, f32), (x, y): (f32, f32)) -> bool {
    (left..left + SLOT).contains(&x) && (top..top + SLOT).contains(&y)
}

const INVENTORY_LINK: &str = "Inventory";
const OFFERED_ROWS: usize = 6;

/// The last row to start from.
pub fn last_row() -> usize {
    let count = Block::ALL.iter().filter(|b| b.is_offered()).count();
    count.div_ceil(HAND_SLOTS).saturating_sub(OFFERED_ROWS)
}

/// The blocks of the creative screen, and their corners.
fn offered(left: f32, top: f32, row: usize) -> impl Iterator<Item = (Block, f32, f32)> {
    let blocks = Block::ALL.into_iter().filter(|block| block.is_offered());
    let shown = blocks.skip(row * HAND_SLOTS);
    shown
        .take(OFFERED_ROWS * HAND_SLOTS)
        .enumerate()
        .map(move |(i, block)| {
            let (column, row) = ((i % HAND_SLOTS) as f32, (i / HAND_SLOTS) as f32);
            (block, left + 8.0 + column * SLOT, top + 17.0 + row * SLOT)
        })
}

/// The block of the creative screen under the mouse.
pub fn offered_at(ui: &Ui, row: usize, mouse: (f32, f32)) -> Option<Block> {
    let (left, top, _) = places(ui, Window::Creative { row });
    let mut blocks = offered(left, top, row);
    blocks
        .find(|(_, x, y)| is_in_slot((*x, *y), mouse))
        .map(|(block, ..)| block)
}

/// Whether the mouse is on the way from the creative screen to the usual one.
pub fn is_on_link(ui: &Ui, (x, y): (f32, f32)) -> bool {
    let (left, top, _) = places(ui, Window::Creative { row: 0 });
    let right = left + PANEL_WIDTH;
    (right - 8.0 - text_width(INVENTORY_LINK)..right).contains(&x) && (top..top + 15.0).contains(&y)
}

pub fn pockets(ui: &mut Ui, slots: &[Stack], window: Window, mouse: (f32, f32)) {
    let (left, top, places) = places(ui, window);
    let hovered = slot_at(ui, window, mouse);
    ui.rectangle(0.0, 0.0, ui.width, ui.height, [0, 0, 0, 90]);
    ui.rectangle(left, top, PANEL_WIDTH, window.height(), [34, 36, 40, 235]);
    let title = match window {
        Window::Inventory => "Crafting",
        Window::Table => "Crafting table",
        Window::Anvil => "Anvil",
        Window::Furnace { .. } => "Furnace",
        Window::Stand { .. } => "Brewing stand",
        Window::Chest { is_double: false } => "Chest",
        Window::Chest { is_double: true } => "Large chest",
        Window::Box => "Shulker box",
        Window::Barrel => "Barrel",
        Window::Hopper => "Hopper",
        Window::Dispenser => "Dispenser",
        Window::Dropper => "Dropper",
        // See `offers`.
        Window::Trade => "",
        Window::Creative { .. } => "Creative",
    };
    ui.text(left + 8.0, top + 5.0, title, WHITE);
    if let Window::Furnace { fire, done } = window {
        let (x, y) = (left + 8.0, top + 17.0);
        // The fire goes down, the work goes right.
        let height = (fire as f32 / 255.0 * 14.0).ceil();
        ui.rectangle(x + 3.0 * SLOT + 6.0, y + SLOT + 2.0, 7.0, 14.0, DARK);
        ui.rectangle(
            x + 3.0 * SLOT + 6.0,
            y + SLOT + 16.0 - height,
            7.0,
            height,
            [236, 150, 60, 255],
        );
        let width = (done as f32 / 255.0 * 40.0).floor();
        ui.rectangle(x + 4.3 * SLOT, y + SLOT + 7.0, 40.0, 5.0, DARK);
        ui.rectangle(x + 4.3 * SLOT, y + SLOT + 7.0, width, 5.0, WHITE);
    } else if let Window::Stand { fuel, done } = window {
        let (x, y) = (left + 8.0, top + 17.0);
        // The fuel goes left, the work goes down.
        let width = (fuel as f32 / 255.0 * SLOT).ceil();
        ui.rectangle(x + SLOT, y + SLOT + 2.0, SLOT, 4.0, DARK);
        ui.rectangle(x + SLOT, y + SLOT + 2.0, width, 4.0, [236, 150, 60, 255]);
        let height = (done as f32 / 255.0 * 14.0).floor();
        ui.rectangle(x + 4.5 * SLOT - 3.0, y + SLOT + 2.0, 5.0, 14.0, DARK);
        ui.rectangle(x + 4.5 * SLOT - 3.0, y + SLOT + 2.0, 5.0, height, WHITE);
    } else if matches!(window, Window::Inventory | Window::Table) {
        ui.text(left + 8.0 + 5.2 * SLOT, top + 23.0 + SLOT, "->", WHITE);
    }
    if let Window::Creative { row } = window {
        let link = INVENTORY_LINK;
        ui.text(
            left + PANEL_WIDTH - 8.0 - text_width(link),
            top + 5.0,
            link,
            GREEN,
        );
        for (block, x, y) in offered(left, top, row) {
            let is_hovered = is_in_slot((x, y), mouse);
            let light = if is_hovered {
                [110, 112, 118, 255]
            } else {
                DARK
            };
            ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, light);
            // Without a number, there is no end to them.
            let size = if block.is_flat() { 16.0 } else { 12.0 };
            let margin = (SLOT - 1.0 - size) / 2.0;
            ui.icon(x + margin, y + margin, size, block);
        }
    } else {
        let y = top + 7.0 + (3.4 + window.more_rows()) * SLOT;
        ui.text(left + 8.0, y, "Inventory", WHITE);
    }
    for (slot, x, y) in places {
        let color = if hovered == Some(slot as u8) {
            [110, 112, 118, 255]
        } else {
            [66, 68, 74, 255]
        };
        ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, color);
        let Some(content) = slots.get(slot) else {
            continue;
        };
        if slot >= ARMOR_START && content.count == 0 {
            // A shadow of what goes there.
            ui.icon(x + 1.5, y + 1.5, 16.0, SHADOWS[slot - ARMOR_START]);
            ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, [66, 68, 74, 200]);
        }
        stack(ui, x, y, content);
    }
    let carried = slots.get(CARRIED_SLOT).filter(|slot| slot.count > 0);
    if let Some(carried) = carried {
        stack(ui, mouse.0 - 8.0, mouse.1 - 8.0, carried);
    } else if let Some(slot) = hovered.and_then(|slot| slots.get(slot as usize))
        && slot.count > 0
    {
        tooltip(ui, mouse, &slot.title());
    } else if let Window::Creative { row } = window
        && let Some(block) = offered_at(ui, row, mouse)
    {
        tooltip(ui, mouse, &block.name());
    }
}

/// Over the screen of `pockets`: the levels it costs and those we have, and what
/// we call the thing.
pub fn anvil(ui: &mut Ui, slots: &[Stack], levels: u32, name: &str) {
    let (left, top, _) = places(ui, Window::Anvil);
    let (left, y) = (left + 8.0, top + 23.0 + SLOT);
    ui.text(left + 2.3 * SLOT, y, "+", WHITE);
    ui.text(left + 5.2 * SLOT, y, "->", WHITE);
    let [Some(first), Some(second)] = FORGED_SLOTS.map(|slot| slots.get(slot)) else {
        return;
    };
    if first.count > 0 {
        let width = PANEL_WIDTH - 16.0;
        ui.rectangle(left, top + 17.0, width, 13.0, DARK);
        // Only its end when it is too long.
        let mut shown = format!("{name}_");
        while text_width(&shown) > width - 6.0 {
            shown.remove(0);
        }
        ui.text(left + 3.0, top + 20.0, &shown, WHITE);
        if name.is_empty() {
            let color = [150, 152, 158, 255];
            ui.text(left + 12.0, top + 20.0, &first.block.name(), color);
        }
    }
    if let Some(Forged { price, .. }) = forge(first, second, name) {
        let color = if levels >= price { GREEN } else { RED };
        let text = format!("Costs {price} levels");
        ui.text(left + SLOT, y + 0.9 * SLOT, &text, color);
    }
}

/// The corner of each offer, two per row.
fn offer_places(ui: &Ui, count: usize) -> impl Iterator<Item = (usize, f32, f32)> {
    let (left, top, _) = places(ui, Window::Trade);
    (0..count).map(move |i| {
        let (column, row) = ((i % 2) as f32, (i / 2) as f32);
        let x = left + 8.0 + column * OFFER_WIDTH;
        (i, x, top + 20.0 + row * (SLOT + 6.0))
    })
}

const OFFER_WIDTH: f32 = 4.5 * SLOT;

pub fn offer_at(ui: &Ui, offers: &[Offer], (x, y): (f32, f32)) -> Option<u8> {
    offer_places(ui, offers.len())
        .find(|(_, left, top)| {
            (*left..left + OFFER_WIDTH - 2.0).contains(&x) && (*top..top + SLOT + 4.0).contains(&y)
        })
        .map(|(i, ..)| i as u8)
}

/// What a villager wants, and what they give for it.
/// Or what a table does to the thing in hand.
/// Or what a beacon can do.
pub fn offers(
    ui: &mut Ui,
    slots: &[Stack],
    offers: &[Offer],
    is_beacon: bool,
    level: u32,
    mouse: (f32, f32),
) {
    let (left, top, _) = places(ui, Window::Trade);
    let is_table = offers.iter().all(|offer| offer.levels > 0);
    let title = match (is_beacon, is_table) {
        (true, _) => "Beacon",
        (_, true) => "Enchanting",
        _ => "Villager",
    };
    ui.text(left + 8.0, top + 5.0, title, WHITE);
    if offers.is_empty() {
        let help = match is_beacon {
            true => "Needs a square of metal under it",
            false => "Hold a tool, a weapon, armor or a book",
        };
        ui.text(left + 8.0, top + 30.0, help, [170, 170, 176, 255]);
    }
    let hovered = offer_at(ui, offers, mouse);
    let places: Vec<_> = offer_places(ui, offers.len()).collect();
    for ((i, x, y), offer) in places.into_iter().zip(offers) {
        let have: u32 = slots
            .iter()
            .take(INVENTORY_SLOTS)
            .filter(|slot| slot.block == offer.wants.block)
            .map(|slot| slot.count)
            .sum();
        let is_possible = offer.left > 0 && have >= offer.wants.count && level >= offer.levels;
        let color = match (is_possible, hovered == Some(i as u8)) {
            (true, true) => [96, 124, 96, 255],
            (true, false) => [70, 90, 70, 255],
            _ => [58, 58, 62, 255],
        };
        ui.rectangle(x, y, OFFER_WIDTH - 2.0, SLOT + 4.0, color);
        stack(ui, x + 4.0, y + 2.0, &offer.wants);
        let arrow = if offer.left > 0 { "->" } else { "x" };
        if offer.levels > 0 {
            // The level it takes.
            let color = if level >= offer.levels { GREEN } else { RED };
            ui.text(x + 1.9 * SLOT, y + 8.0, &offer.levels.to_string(), color);
        } else {
            ui.text(x + 1.9 * SLOT, y + 8.0, arrow, WHITE);
        }
        stack(ui, x + 2.9 * SLOT, y + 2.0, &offer.gives);
    }
    if let Some(i) = hovered
        && let Some(offer) = offers.get(i as usize)
    {
        let name = |stack: &Stack| format!("{} {}", stack.count, stack.block.name());
        let effect = is_beacon.then(|| world::BEACON_EFFECTS[i as usize].0);
        let text = match offer.left {
            left if let Some(effect) = effect => match left {
                0 => format!("{}: Works now", effect.name()),
                _ => format!("{} for {}", effect.name(), name(&offer.wants)),
            },
            _ if offer.levels > 0 => offer.gives.title(),
            0 => "Come back later".into(),
            _ if offer.gives.is_enchanted() => {
                format!("{}, for {}", offer.gives.title(), name(&offer.wants))
            }
            _ => format!("{} for {}", name(&offer.gives), name(&offer.wants)),
        };
        tooltip(ui, mouse, &text);
    }
}

/// Next to the mouse, never off the screen. One line per power.
fn tooltip(ui: &mut Ui, mouse: (f32, f32), text: &str) {
    const LINE: f32 = 10.0;
    let lines: Vec<&str> = text.split([':', ',']).map(str::trim).collect();
    let widest = lines
        .iter()
        .map(|line| text_width(line))
        .fold(0.0, f32::max);
    let (width, height) = (widest + 5.0, lines.len() as f32 * LINE + 3.0);
    let x = (mouse.0 + 8.0).min(ui.width - width).max(0.0);
    let y = (mouse.1 - 10.0).min(ui.height - height).max(0.0);
    ui.rectangle(x, y, width, height, [20, 12, 30, 235]);
    for (i, line) in lines.iter().enumerate() {
        let color = if i == 0 { WHITE } else { [186, 160, 220, 255] };
        ui.text(x + 3.0, y + 2.0 + i as f32 * LINE, line, color);
    }
}

fn stack(ui: &mut Ui, x: f32, y: f32, slot: &Stack) {
    if slot.count == 0 {
        return;
    }
    if slot.is_enchanted() {
        ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, [136, 84, 190, 150]);
    }
    if slot.block.is_flat() {
        ui.icon(x + 1.5, y + 1.5, 16.0, slot.block);
    } else {
        ui.icon(x + 3.5, y + 2.0, 12.0, slot.block);
    }
    if let Some(most) = slot.block.durability().filter(|_| slot.wear > 0) {
        // From green to red.
        let left = 1.0 - slot.wear as f32 / most as f32;
        let color = [(255.0 * (1.0 - left)) as u8, (220.0 * left) as u8, 40, 255];
        ui.rectangle(x + 2.0, y + 16.0, 15.0, 2.0, [0, 0, 0, 255]);
        ui.rectangle(x + 2.0, y + 16.0, (15.0 * left).ceil(), 1.0, color);
    }
    // Obvious for tools.
    if slot.count > 1 || !slot.block.is_item() {
        let count = slot.count.to_string();
        let right = x + SLOT - 1.0 - text_width(&count);
        ui.text(right + 1.0, y + 12.0, &count, [0, 0, 0, 255]);
        ui.text(right, y + 11.0, &count, WHITE);
    }
}

/// Above the slots, in the middle.
pub fn hint(ui: &mut Ui, text: &str) {
    let x = ((ui.width - text_width(text)) / 2.0).floor();
    ui.label(x, ui.height - SLOT - 36.0, text);
}

pub fn inventory(ui: &mut Ui, slots: &[Stack], selected: usize) {
    if let Some(other) = slots.get(OFF_HAND).filter(|slot| slot.count > 0) {
        let (x, y) = (hand_left(ui) - SLOT - 6.0, ui.height - SLOT - 2.0);
        ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, [60, 60, 60, 220]);
        stack(ui, x, y, other);
    }
    let slots = &slots[..slots.len().min(HAND_SLOTS)];
    let left = hand_left(ui);
    let top = ui.height - SLOT - 2.0;
    for (i, slot) in slots.iter().enumerate() {
        let x = left + i as f32 * SLOT;
        if i == selected {
            ui.rectangle(x - 1.0, top - 1.0, SLOT + 1.0, SLOT + 1.0, WHITE);
        }
        ui.rectangle(x, top, SLOT - 1.0, SLOT - 1.0, [60, 60, 60, 220]);
        stack(ui, x, top, slot);
    }
}

/// The left of the slots in hand.
fn hand_left(ui: &Ui) -> f32 {
    ((ui.width - HAND_SLOTS as f32 * SLOT) / 2.0).floor()
}

/// Legs of meat, from the right.
pub fn hunger(ui: &mut Ui, food: u8) {
    const SHAPE: [&str; 7] = [
        "  mmm  ", " mmmmm ", " mmmmm ", " mmmmm ", "  mmm  ", " b     ", "b      ",
    ];
    let right = hand_left(ui) + HAND_SLOTS as f32 * SLOT - 1.0;
    let top = ui.height - SLOT - 13.0;
    for leg in 0..10 {
        let x = right - 7.0 - leg as f32 * 8.0;
        for (row, line) in SHAPE.iter().enumerate() {
            for (column, letter) in line.bytes().enumerate() {
                // Worth 2, like hearts: the left half goes first.
                let full = food > leg * 2 + (column < 3) as u8;
                let color = match letter {
                    b' ' => continue,
                    _ if !full => DARK,
                    b'b' => [232, 222, 204, 255],
                    _ => [176, 108, 62, 255],
                };
                ui.rectangle(x + column as f32, top + row as f32, 1.0, 1.0, color);
            }
        }
    }
}

/// At the bottom of the screen, for those who burn.
pub fn flames(ui: &mut Ui, time: f64) {
    let size = ui.height * 0.4;
    let count = (ui.width / size).ceil() as i32;
    for i in 0..count {
        let jump = ((time * 9.0 + i as f64 * 2.0).sin() * 6.0) as f32;
        let top = ui.height - size * 0.72 + jump;
        ui.icon(i as f32 * size, top, size, Block::Fire);
    }
}

/// The level, over a bar for the next one.
pub fn experience(ui: &mut Ui, (level, part): (u32, u8)) {
    let width = HAND_SLOTS as f32 * SLOT - 1.0;
    let (left, top) = (hand_left(ui), ui.height - SLOT - 6.0);
    ui.rectangle(left, top, width, 2.0, DARK);
    ui.rectangle(left, top, (width * part as f32 / 255.0).floor(), 2.0, GREEN);
    if level > 0 {
        let text = level.to_string();
        let x = ((ui.width - text_width(&text)) / 2.0).floor();
        ui.text(x + 1.0, top - 7.0, &text, [0, 0, 0, 255]);
        ui.text(x, top - 8.0, &text, GREEN);
    }
}

/// What potions still do, from the top right corner.
pub fn effects(ui: &mut Ui, effects: &Effects) {
    for (i, (effect, level, seconds)) in effects.all().enumerate() {
        let y = 4.0 + i as f32 * 18.0;
        let seconds = seconds.ceil() as u32;
        let level = if level > 1 && effect != world::Effect::Absorption {
            format!("{level} ")
        } else {
            String::new()
        };
        let text = format!("{level}{}:{:02}", seconds / 60, seconds % 60);
        ui.icon(ui.width - 20.0, y, 16.0, effect.potion());
        ui.text(ui.width - 22.0 - text_width(&text), y + 5.0, &text, WHITE);
    }
}

/// What is left of the dragon, up to 255.
pub fn boss(ui: &mut Ui, left: u8, is_wither: bool) {
    const WIDTH: f32 = 180.0;
    if left == 0 {
        return;
    }
    let name = if is_wither { "Wither" } else { "Ender Dragon" };
    let x = ((ui.width - WIDTH) / 2.0).floor();
    let text_x = ((ui.width - text_width(name)) / 2.0).floor();
    ui.text(text_x, 5.0, name, [255; 4]);
    ui.rectangle(x - 1.0, 15.0, WIDTH + 2.0, 6.0, [16, 8, 20, 220]);
    let full = (WIDTH * left as f32 / 255.0).ceil();
    ui.rectangle(x, 16.0, full, 4.0, [200, 70, 210, 255]);
}

pub const BUBBLES: u8 = 10;

/// Above the food, only under water.
pub fn breath(ui: &mut Ui, bubbles: u8) {
    if bubbles >= BUBBLES {
        return;
    }
    let right = hand_left(ui) + HAND_SLOTS as f32 * SLOT - 1.0;
    let top = ui.height - SLOT - 23.0;
    for bubble in 0..bubbles {
        let x = right - 7.0 - bubble as f32 * 8.0;
        let blue = [120, 176, 236, 255];
        for (left, down, width, height) in [
            (2.0, 0.0, 3.0, 1.0),
            (2.0, 6.0, 3.0, 1.0),
            (0.0, 2.0, 1.0, 3.0),
            (6.0, 2.0, 1.0, 3.0),
            (1.0, 1.0, 1.0, 1.0),
            (5.0, 1.0, 1.0, 1.0),
            (1.0, 5.0, 1.0, 1.0),
            (5.0, 5.0, 1.0, 1.0),
        ] {
            ui.rectangle(x + left, top + down, width, height, blue);
        }
        ui.rectangle(x + 2.0, top + 2.0, 1.0, 1.0, WHITE);
    }
}

/// Above the hearts, only with some on.
pub fn armor(ui: &mut Ui, slots: &[Stack]) {
    const SHAPE: [&str; 7] = [
        "xx   xx", "xxx xxx", "xxxxxxx", " xxxxx ", " xxxxx ", " xxxxx ", " xxxxx ",
    ];
    let worn = slots.iter().skip(ARMOR_START);
    let points: u8 = worn.map(|slot| slot.block.protection()).sum();
    if points == 0 {
        return;
    }
    let left = hand_left(ui);
    let top = ui.height - SLOT - 23.0;
    for plate in 0..10 {
        for (row, line) in SHAPE.iter().enumerate() {
            for (column, letter) in line.bytes().enumerate() {
                if letter == b' ' {
                    continue;
                }
                let full = points > plate * 2 + (column > 3) as u8;
                let color = if full { [206, 210, 218, 255] } else { DARK };
                let (x, y) = (left + plate as f32 * 8.0 + column as f32, top + row as f32);
                ui.rectangle(x, y, 1.0, 1.0, color);
            }
        }
    }
}

/// `shield` is in yellow, after the armor: the level is beside the others.
pub fn health(ui: &mut Ui, health: u8, shield: u8) {
    let left = hand_left(ui);
    let top = ui.height - SLOT - 13.0;
    for heart in 0..MAX_HEALTH / 2 + shield.div_ceil(2) {
        let (health, color, top) = match heart.checked_sub(MAX_HEALTH / 2) {
            None => (health, [220, 30, 30, 255], top),
            Some(_) => (MAX_HEALTH + shield, [236, 186, 44, 255], top - 10.0),
        };
        let x = left + heart as f32 * 8.0;
        for (row, (start, width)) in [(1, 2), (0, 7), (0, 7), (1, 5), (2, 3), (3, 1)]
            .into_iter()
            .enumerate()
        {
            let y = top + row as f32;
            let mut bar = |start: i32, width: i32| {
                for i in start..start + width {
                    // A heart is worth 2: the right half goes first.
                    let full = health > heart * 2 + (i > 3) as u8;
                    let color = if full { color } else { DARK };
                    ui.rectangle(x + i as f32, y, 1.0, 1.0, color);
                }
            };
            bar(start, width);
            if row == 0 {
                bar(4, 2);
            }
        }
    }
}

pub fn lines<'a>(ui: &mut Ui, lines: impl IntoIterator<Item = &'a String>) {
    for (i, line) in lines.into_iter().enumerate() {
        ui.label(2.0, 2.0 + i as f32 * 10.0, line);
    }
}

pub fn players(ui: &mut Ui, names: &[String]) {
    let title = format!("{} connected", names.len());
    centered(ui, 20.0, std::iter::once(&title).chain(names));
}

/// Empty lines only leave some room.
pub fn centered<'a>(ui: &mut Ui, top: f32, lines: impl IntoIterator<Item = &'a String>) {
    for (i, line) in lines.into_iter().enumerate() {
        if !line.is_empty() {
            let x = (ui.width - text_width(line)) / 2.0;
            ui.label(x.floor(), top + i as f32 * 10.0, line);
        }
    }
}

/// What was said, the last at the bottom, and what we are writing.
pub fn chat(ui: &mut Ui, lines: &[&str], typed: Option<&str>) {
    const LINE: f32 = 10.0;
    const LINES: usize = 10;
    let per_line = ((ui.width - 8.0) / font::LETTER_WIDTH as f32).max(1.0) as usize;
    let typed = typed.map(|typed| format!("> {typed}_"));
    let mut rows = Vec::new();
    for line in lines.iter().copied().chain(typed.as_deref()) {
        let letters: Vec<char> = line.chars().collect();
        let parts = letters.chunks(per_line);
        rows.extend(parts.map(|part| part.iter().collect::<String>()));
    }
    let bottom = ui.height - SLOT - 40.0;
    for (i, row) in rows.iter().rev().take(LINES).enumerate() {
        ui.label(2.0, bottom - i as f32 * LINE, row);
    }
}

/// The sign we are writing on.
pub fn sign(ui: &mut Ui, text: &str) {
    const LINE: f32 = 11.0;
    let width = SIGN_LETTERS as f32 * font::LETTER_WIDTH as f32 + 12.0;
    let height = SIGN_LINES as f32 * LINE + 8.0;
    let (left, top) = (
        ((ui.width - width) / 2.0).floor(),
        ((ui.height - height) / 2.0).floor(),
    );
    ui.rectangle(
        left - 2.0,
        top - 2.0,
        width + 4.0,
        height + 4.0,
        [70, 50, 30, 255],
    );
    ui.rectangle(left, top, width, height, [178, 142, 92, 255]);
    let count = text.split('\n').count();
    for (i, line) in text.split('\n').enumerate() {
        let line_width = text_width(line);
        let x = (left + (width - line_width) / 2.0).floor();
        let y = top + 5.0 + i as f32 * LINE;
        ui.text(x, y, line, [30, 22, 16, 255]);
        if i + 1 == count {
            ui.text(x + line_width, y, "_", [30, 22, 16, 255]);
        }
    }
    let hint = "Enter: next line, Escape: done";
    let x = ((ui.width - text_width(hint)) / 2.0).floor();
    ui.label(x, top + height + 6.0, hint);
}

pub fn message(ui: &mut Ui, text: &str) {
    let x = (ui.width - text_width(text)) / 2.0;
    ui.label(x.floor(), (ui.height * 0.35).floor(), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offered_block_can_be_clicked_once() {
        let ui = Ui::new(1280, 720);
        let mut found = std::collections::HashSet::new();
        for row in 0..=last_row() {
            let (left, top, _) = places(&ui, Window::Creative { row });
            for (block, x, y) in offered(left, top, row) {
                let mouse = (x + 5.0, y + 5.0);
                assert_eq!(offered_at(&ui, row, mouse), Some(block));
                assert_eq!(slot_at(&ui, Window::Creative { row }, mouse), None);
                assert!(!is_on_link(&ui, mouse));
                found.insert(block as u16);
            }
        }
        let all = Block::ALL.iter().filter(|block| block.is_offered());
        assert_eq!(found.len(), all.count());
    }

    #[test]
    fn hearts_and_food_are_above_the_hand() {
        let mut ui = Ui::new(1920, 1080);
        health(&mut ui, 7, 4);
        hunger(&mut ui, 20);
        let left = hand_left(&ui) / ui.width * 2.0 - 1.0;
        assert!((-1.0..0.0).contains(&left));
        assert!(
            ui.corners()
                .all(|[x, y]| x.abs() <= -left + 1e-3 && y < -0.7)
        );
    }

    #[test]
    fn every_slot_can_be_clicked() {
        for size in [(1280, 720), (1920, 1080), (2560, 1440)] {
            let ui = Ui::new(size.0, size.1);
            let furnace = Window::Furnace { fire: 0, done: 0 };
            for (window, more) in [
                (Window::Inventory, 4 + 1 + 5),
                (Window::Table, 9 + 1),
                (furnace, 3),
                (Window::Chest { is_double: false }, 27),
                (Window::Chest { is_double: true }, 54),
                (Window::Box, 27),
                (Window::Barrel, 27),
                (Window::Hopper, 5),
                (Window::Dispenser, 9),
            ] {
                let (_, _, places) = places(&ui, window);
                assert_eq!(places.len(), GRID_START + more);
                for (slot, x, y) in places {
                    assert!(x > 0.0 && x + SLOT < ui.width && y > 0.0 && y + SLOT < ui.height);
                    let found = slot_at(&ui, window, (x + 9.0, y + 9.0));
                    assert_eq!(found, Some(slot as u8));
                }
                assert_eq!(slot_at(&ui, window, (0.0, 0.0)), Some(OUTSIDE));
            }
        }
    }
}
