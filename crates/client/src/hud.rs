//! What is drawn over the world.

use protocol::{HAND_SLOTS, INVENTORY_SLOTS, MAX_HEALTH, Stack};
use world::RECIPES;

use crate::ui::{Ui, WHITE, text_width};

const SLOT: f32 = 20.0;
const DARK: [u8; 4] = [0, 0, 0, 130];

pub fn crosshair(ui: &mut Ui) {
    let (x, y) = ((ui.width / 2.0).floor(), (ui.height / 2.0).floor());
    ui.rectangle(x - 4.0, y, 9.0, 1.0, [255, 255, 255, 200]);
    ui.rectangle(x, y - 4.0, 1.0, 4.0, [255, 255, 255, 200]);
    ui.rectangle(x, y + 1.0, 1.0, 4.0, [255, 255, 255, 200]);
}

/// A place that can be clicked in the inventory screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Slot(usize),
    Recipe(usize),
}

const RECIPES_PER_ROW: usize = 7;
const PANEL_WIDTH: f32 = 16.0 * SLOT + 24.0;
const PANEL_HEIGHT: f32 = 5.0 * SLOT + 40.0;

/// Pockets on the left, with what can be held below, and recipes on the right.
fn places(ui: &Ui) -> (f32, f32, Vec<(Place, f32, f32)>) {
    let left = ((ui.width - PANEL_WIDTH) / 2.0).floor();
    let top = ((ui.height - PANEL_HEIGHT) / 2.0).floor();
    let slots = (0..INVENTORY_SLOTS).map(|i| {
        let (column, row) = (i % HAND_SLOTS, i / HAND_SLOTS);
        let y = match row {
            0 => 3.0 * SLOT + 6.0,
            _ => (row - 1) as f32 * SLOT,
        };
        let x = left + 8.0 + column as f32 * SLOT;
        (Place::Slot(i), x, top + 16.0 + y)
    });
    let recipes = (0..RECIPES.len()).map(|i| {
        let (column, row) = (i % RECIPES_PER_ROW, i / RECIPES_PER_ROW);
        let x = left + 16.0 + (HAND_SLOTS + column) as f32 * SLOT;
        (Place::Recipe(i), x, top + 16.0 + row as f32 * SLOT)
    });
    (left, top, slots.chain(recipes).collect())
}

pub fn place_at(ui: &Ui, (x, y): (f32, f32)) -> Option<Place> {
    let (_, _, places) = places(ui);
    places
        .into_iter()
        .find(|(_, left, top)| (*left..left + SLOT).contains(&x) && (*top..top + SLOT).contains(&y))
        .map(|(place, ..)| place)
}

/// `carried` is the slot whose content follows the mouse.
pub fn pockets(ui: &mut Ui, slots: &[Stack], carried: Option<usize>, mouse: (f32, f32)) {
    let (left, top, places) = places(ui);
    let hovered = place_at(ui, mouse);
    ui.rectangle(left, top, PANEL_WIDTH, PANEL_HEIGHT, [34, 36, 40, 225]);
    ui.text(left + 8.0, top + 5.0, "Inventory", WHITE);
    let recipes_left = left + 16.0 + HAND_SLOTS as f32 * SLOT;
    ui.text(recipes_left, top + 5.0, "Craft", WHITE);
    let has = |block, count| {
        let same = slots.iter().filter(|slot| slot.block == block);
        same.map(|slot| slot.count).sum::<u32>() >= count
    };
    for (place, x, y) in places {
        let color = if hovered == Some(place) {
            [110, 112, 118, 255]
        } else {
            [66, 68, 74, 255]
        };
        ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, color);
        match place {
            Place::Slot(i) if carried != Some(i) => {
                if let Some(slot) = slots.get(i) {
                    stack(ui, x, y, slot);
                }
            }
            Place::Slot(_) => {}
            Place::Recipe(i) => {
                let recipe = &RECIPES[i];
                ui.icon(x + 1.5, y + 1.5, 16.0, recipe.makes);
                if !recipe
                    .needs
                    .iter()
                    .all(|(block, count)| has(*block, *count))
                {
                    ui.rectangle(x, y, SLOT - 1.0, SLOT - 1.0, [34, 36, 40, 170]);
                }
            }
        }
    }
    let help = match hovered {
        Some(Place::Recipe(i)) => {
            let recipe = &RECIPES[i];
            let needs: Vec<String> = recipe
                .needs
                .iter()
                .map(|(block, count)| format!("{count} {}", block.name()))
                .collect();
            let name = recipe.makes.name();
            format!("{} {name}: {}", recipe.count, needs.join(", "))
        }
        Some(Place::Slot(i)) => match slots.get(i) {
            Some(slot) if slot.count > 0 => slot.block.name(),
            _ => String::new(),
        },
        None => "Click a stack, then where it goes.   Q: throw one".into(),
    };
    ui.text(left + 8.0, top + PANEL_HEIGHT - 13.0, &help, WHITE);
    if let Some(slot) = carried.and_then(|i| slots.get(i)) {
        stack(ui, mouse.0 - 8.0, mouse.1 - 8.0, slot);
    }
}

fn stack(ui: &mut Ui, x: f32, y: f32, slot: &Stack) {
    if slot.count == 0 {
        return;
    }
    if slot.block.is_item() {
        ui.icon(x + 1.5, y + 1.5, 16.0, slot.block);
    } else {
        ui.icon(x + 3.5, y + 2.0, 12.0, slot.block);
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
    ui.label(x, ui.height - SLOT - 30.0, text);
}

pub fn inventory(ui: &mut Ui, slots: &[Stack], selected: usize) {
    let slots = &slots[..slots.len().min(HAND_SLOTS)];
    let left = ((ui.width - slots.len() as f32 * SLOT) / 2.0).floor();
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

pub fn health(ui: &mut Ui, health: u8, slots: usize) {
    let left = ((ui.width - slots as f32 * SLOT) / 2.0).floor();
    let top = ui.height - SLOT - 13.0;
    for heart in 0..MAX_HEALTH / 2 {
        let x = left + heart as f32 * 9.0;
        for (row, (start, width)) in [(1, 2), (0, 7), (0, 7), (1, 5), (2, 3), (3, 1)]
            .into_iter()
            .enumerate()
        {
            let y = top + row as f32;
            let mut bar = |start: i32, width: i32| {
                for i in start..start + width {
                    // A heart is worth 2: the right half goes first.
                    let full = health > heart * 2 + (i > 3) as u8;
                    let color = if full { [220, 30, 30, 255] } else { DARK };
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

pub fn message(ui: &mut Ui, text: &str) {
    let x = (ui.width - text_width(text)) / 2.0;
    ui.label(x.floor(), (ui.height * 0.35).floor(), text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_in_the_inventory_can_be_clicked() {
        for size in [(1280, 720), (1920, 1080), (2560, 1440)] {
            let ui = Ui::new(size.0, size.1);
            let (_, _, places) = places(&ui);
            assert_eq!(places.len(), INVENTORY_SLOTS + RECIPES.len());
            for (place, x, y) in places {
                assert!(x > 0.0 && x + SLOT < ui.width && y > 0.0 && y + SLOT < ui.height);
                assert_eq!(place_at(&ui, (x + 9.0, y + 9.0)), Some(place));
            }
            assert_eq!(place_at(&ui, (0.0, 0.0)), None);
        }
    }
}
