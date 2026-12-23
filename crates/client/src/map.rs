//! What a map in hand shows: the land around, seen from above.

use glam::{DVec2, DVec3, IVec2, Vec3Swizzles};
use world::{CHUNK_SIZE, World};

use crate::{
    textures::{MAP_TILES, SIZE, map_layer},
    ui::{Ui, WHITE, text_width},
};

/// Tiles per side. Each is a column, two blocks per pixel.
const WIDE: i32 = 8;
const BLOCKS_PER_PIXEL: i32 = CHUNK_SIZE / SIZE as i32;
/// Of what is shown, in pixels: one tile less, or the borders would be missing.
const SHOWN: f32 = ((WIDE - 1) * SIZE as i32) as f32;
const MOST_PER_FRAME: usize = 2;

/// Images of the columns around, kept on the graphics card.
pub struct Map {
    /// The column that each tile shows. One further takes the place of one that
    /// isn't shown anymore.
    tiles: [Option<IVec2>; MAP_TILES],
    next: usize,
    /// To send to the graphics card: the layer, and its pixels.
    pub painted: Vec<(u16, Vec<[u8; 4]>)>,
}

fn tile_of(column: IVec2) -> usize {
    let place = column.rem_euclid(IVec2::splat(WIDE));
    (place.x + place.y * WIDE) as usize
}

fn columns_shown(center: DVec3) -> impl Iterator<Item = IVec2> {
    let corner = center.xz() - (SHOWN as i32 * BLOCKS_PER_PIXEL / 2) as f64;
    let first = (corner / CHUNK_SIZE as f64).floor().as_ivec2();
    (0..WIDE * WIDE).map(move |i| first + IVec2::new(i % WIDE, i / WIDE))
}

impl Map {
    pub fn new() -> Self {
        Self {
            tiles: [None; MAP_TILES],
            next: 0,
            painted: Vec::new(),
        }
    }

    /// Paints a few tiles: first those that are missing, then the others again,
    /// one after another, because blocks change.
    pub fn update(&mut self, world: &World, center: DVec3) {
        let mut wanted: Vec<IVec2> = columns_shown(center)
            .filter(|column| self.tiles[tile_of(*column)] != Some(*column))
            .filter(|column| world.columns.contains_key(column))
            .take(MOST_PER_FRAME)
            .collect();
        if wanted.is_empty() {
            self.next = (self.next + 1) % MAP_TILES;
            wanted.extend(self.tiles[self.next]);
        }
        for column in wanted {
            if let Some(blocks) = world.columns.get(&column) {
                let north = world.columns.get(&(column - IVec2::Y));
                let pixels = halved(&world::seen_from_above(blocks, north));
                self.tiles[tile_of(column)] = Some(column);
                self.painted.push((map_layer(tile_of(column)), pixels));
            }
        }
    }

    /// `others` are friends, and `start` where compasses point.
    pub fn draw<'a>(
        &self,
        ui: &mut Ui,
        (center, yaw): (DVec3, f32),
        start: Option<DVec3>,
        others: impl Iterator<Item = (&'a str, DVec3)>,
    ) {
        const BORDER: f32 = 6.0;
        let left = ui.width - SHOWN - BORDER * 2.0;
        let top = ui.height - SHOWN - BORDER * 2.0;
        let around = |ui: &mut Ui, out: f32, color| {
            let side = SHOWN + out * 2.0;
            ui.rectangle(left - out, top - out, side, side, color);
        };
        around(ui, BORDER, [214, 196, 152, 255]);
        around(ui, 1.0, [122, 98, 66, 255]);
        around(ui, 0.0, [190, 172, 130, 255]);
        let on_map = |place: DVec2| {
            let away = (place - center.xz()) / BLOCKS_PER_PIXEL as f64;
            away.as_vec2() + SHOWN / 2.0
        };
        for column in columns_shown(center) {
            let tile = tile_of(column);
            if self.tiles[tile] != Some(column) {
                continue;
            }
            let corner = on_map((column * CHUNK_SIZE).as_dvec2()).floor();
            let size = SIZE as f32;
            let first = corner.max(glam::Vec2::ZERO);
            let last = (corner + size).min(glam::Vec2::splat(SHOWN));
            if first.cmplt(last).all() {
                let (from, to) = ((first - corner) / size, (last - corner) / size);
                ui.image(
                    [
                        left + first.x,
                        top + first.y,
                        last.x - first.x,
                        last.y - first.y,
                    ],
                    [from.x, from.y, to.x, to.y],
                    map_layer(tile),
                );
            }
        }
        let dot = |ui: &mut Ui, place: DVec2, size: f32, color| {
            // At the border when it is further.
            let at = on_map(place).clamp(glam::Vec2::splat(2.0), glam::Vec2::splat(SHOWN - 2.0));
            let (x, y) = (left + at.x, top + at.y);
            let mut square = |size: f32, color| {
                ui.rectangle(
                    (x - size / 2.0).round(),
                    (y - size / 2.0).round(),
                    size,
                    size,
                    color,
                );
            };
            square(size + 2.0, [30, 28, 32, 255]);
            square(size, color);
            (x, y)
        };
        if let Some(start) = start {
            dot(ui, start.xz(), 3.0, [214, 66, 56, 255]);
        }
        for (name, place) in others {
            let (x, y) = dot(ui, place.xz(), 3.0, [250, 214, 96, 255]);
            let x = (x - text_width(name) / 2.0).clamp(left, left + SHOWN - text_width(name));
            ui.text(x.round(), (y - 11.0).max(top).round(), name, WHITE);
        }
        dot(ui, center.xz(), 3.0, WHITE);
        // Where we look.
        let ahead = DVec2::new(yaw.sin() as f64, -yaw.cos() as f64) * 8.0;
        dot(ui, center.xz() + ahead, 1.0, WHITE);
    }
}

/// One pixel for each square of 4 blocks.
fn halved(blocks: &[[u8; 3]]) -> Vec<[u8; 4]> {
    let (size, wide) = (SIZE as usize, CHUNK_SIZE as usize);
    let square = |i: usize| {
        let corner = i / size * 2 * wide + i % size * 2;
        [0, 1, wide, wide + 1].map(|offset| blocks[corner + offset])
    };
    let mean = |i: usize| {
        let four = square(i);
        let part = |channel: usize| {
            let sum: u32 = four.iter().map(|color| color[channel] as u32).sum();
            (sum / 4) as u8
        };
        [part(0), part(1), part(2), 255]
    };
    (0..size * size).map(mean).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, sync::Arc};
    use world::{Block, Chunk, Column};

    #[test]
    fn a_map_follows_and_sees_changes() {
        let mut world = World::default();
        for (x, z) in (-9..12).flat_map(|x| (-9..9).map(move |z| (x, z))) {
            let mut column: Column = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            column[0] = Arc::new(Chunk::filled(Block::Sand));
            world.columns.insert(IVec2::new(x, z), column);
        }
        let mut map = Map::new();
        let paint = |map: &mut Map, world: &World, center| {
            for _ in 0..MAP_TILES * 2 {
                map.update(world, center);
            }
            let painted = std::mem::take(&mut map.painted);
            painted
                .into_iter()
                .collect::<std::collections::HashMap<_, _>>()
        };
        for center in [DVec3::ZERO, DVec3::new(70.0, 40.0, -31.0)] {
            let tiles: HashSet<usize> = columns_shown(center).map(tile_of).collect();
            assert_eq!(tiles.len(), MAP_TILES, "each has its own tile");
            paint(&mut map, &world, center);
            assert!(columns_shown(center).all(|c| map.tiles[tile_of(c)] == Some(c)));
        }
        let center = DVec3::new(70.0, 40.0, -31.0);
        for (x, z) in [(64, -32), (65, -32), (64, -31), (65, -31)] {
            world.set_block(glam::IVec3::new(x, 32, z), Block::Snow);
        }
        let painted = paint(&mut map, &world, center);
        let pixels = &painted[&map_layer(tile_of(IVec2::new(2, -1)))];
        assert!(
            pixels[0][2] > pixels[40][2] + 40,
            "{:?} {:?}",
            pixels[0],
            pixels[40]
        );
    }
}
