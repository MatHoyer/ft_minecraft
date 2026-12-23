//! What is drawn over the world.

use protocol::{MAX_HEALTH, Stack};

use crate::ui::{Ui, WHITE, text_width};

const SLOT: f32 = 20.0;
const DARK: [u8; 4] = [0, 0, 0, 130];

pub fn crosshair(ui: &mut Ui) {
    let (x, y) = ((ui.width / 2.0).floor(), (ui.height / 2.0).floor());
    ui.rectangle(x - 4.0, y, 9.0, 1.0, [255, 255, 255, 200]);
    ui.rectangle(x, y - 4.0, 1.0, 4.0, [255, 255, 255, 200]);
    ui.rectangle(x, y + 1.0, 1.0, 4.0, [255, 255, 255, 200]);
}

pub fn inventory(ui: &mut Ui, slots: &[Stack], selected: usize) {
    let left = ((ui.width - slots.len() as f32 * SLOT) / 2.0).floor();
    let top = ui.height - SLOT - 2.0;
    for (i, slot) in slots.iter().enumerate() {
        let x = left + i as f32 * SLOT;
        if i == selected {
            ui.rectangle(x - 1.0, top - 1.0, SLOT + 1.0, SLOT + 1.0, WHITE);
        }
        ui.rectangle(x, top, SLOT - 1.0, SLOT - 1.0, [60, 60, 60, 220]);
        if slot.count > 0 {
            ui.icon(x + 3.5, top + 2.0, 12.0, slot.block);
            let count = slot.count.to_string();
            let right = x + SLOT - 1.0 - text_width(&count);
            ui.text(right + 1.0, top + 12.0, &count, [0, 0, 0, 255]);
            ui.text(right, top + 11.0, &count, WHITE);
        }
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
