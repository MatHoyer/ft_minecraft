//! The world seen from above, for maps.

use glam::IVec3;

use crate::{Block, CHUNK_SIZE, Column, WORLD_HEIGHT};

/// The colors of a column, x first. The one north of it is for the shadows.
pub fn seen_from_above(column: &Column, north: Option<&Column>) -> Vec<[u8; 3]> {
    let mut pixels = Vec::with_capacity((CHUNK_SIZE * CHUNK_SIZE) as usize);
    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let (block, height, depth) = top(column, x, z);
            let behind = match z {
                0 => north.map(|north| top(north, x, CHUNK_SIZE - 1).1),
                _ => Some(top(column, x, z - 1).1),
            };
            let light = if depth > 0 {
                // Darker where it is deep.
                1.0 - depth.min(16) as f32 * 0.025
            } else {
                // Slopes that face north are in the light.
                1.0 + (height - behind.unwrap_or(height)).clamp(-3, 3) as f32 * 0.07
            };
            pixels.push(map_color(block).map(|part| (part as f32 * light).min(255.0) as u8));
        }
    }
    pixels
}

/// The highest block that isn't air, how high it is, and how deep if it is water.
fn top(column: &Column, x: i32, z: i32) -> (Block, i32, i32) {
    let at = |y: i32| column[(y / CHUNK_SIZE) as usize].get(IVec3::new(x, y % CHUNK_SIZE, z));
    let mut y = WORLD_HEIGHT - 1;
    while y > 0 {
        if y % CHUNK_SIZE == CHUNK_SIZE - 1 && column[(y / CHUNK_SIZE) as usize].is_only(Block::Air)
        {
            y -= CHUNK_SIZE;
            continue;
        }
        let block = at(y);
        // Grass would hide the color of the ground.
        if block == Block::Air || block.is_plant() && !block.is_crop() {
            y -= 1;
            continue;
        }
        let depth = match block.is_water() {
            true => {
                (0..y)
                    .rev()
                    .take_while(|below| at(*below).is_water())
                    .count() as i32
                    + 1
            }
            false => 0,
        };
        return (block, y, depth);
    }
    (Block::Air, 0, 0)
}

pub fn map_color(block: Block) -> [u8; 3] {
    use Block::*;
    match block.material() {
        _ if block.is_water() => [62, 108, 176],
        _ if block.is_lava() => [226, 116, 40],
        _ if block.is_bush() => [70, 106, 58],
        _ if block.is_crop() => [186, 172, 84],
        Air => [24, 28, 34],
        Grass => [108, 148, 82],
        JungleGrass => [88, 142, 72],
        SwampGrass => [98, 112, 70],
        SavannaGrass => [168, 158, 98],
        OakLeaves => [74, 110, 56],
        JungleLeaves => [56, 104, 46],
        SequoiaLeaves => [54, 84, 62],
        AcaciaLeaves => [108, 122, 64],
        Dirt | Farmland | WetFarmland => [134, 104, 78],
        Mud | SoulSand => [92, 78, 66],
        Sand | Sandstone | EndStone => [216, 204, 164],
        RedSand => [190, 124, 82],
        RedClay => [158, 84, 62],
        OrangeClay => [186, 118, 70],
        PaleClay => [204, 176, 152],
        _ if block.material() == QuartzBlock => [236, 230, 222],
        EmeraldBlock => [84, 196, 122],
        LapisBlock => [62, 88, 176],
        RedstoneBlock => [178, 48, 40],
        CoalBlock => [38, 38, 42],
        HayBale => [204, 172, 72],
        BeeNest | FullBeeNest | Beehive | FullBeehive | HoneyBlock => [216, 160, 70],
        Snow => [240, 244, 246],
        Ice | PackedIce => [168, 200, 232],
        Cactus => [86, 126, 70],
        OakLog | JungleLog | SequoiaLog | AcaciaLog => [112, 86, 58],
        Planks | NoteBlock | Jukebox | CraftingTable | Chest | Barrel | Door | Bookshelf => {
            [176, 142, 98]
        }
        _ if let Some(color) = block.color() => crate::COLORS[color].light,
        _ if let Some((_, color)) = block.dyed() => crate::COLORS[color].light,
        Clay => [160, 166, 178],
        _ if block.material() == Bricks => [150, 90, 76],
        Terracotta => [154, 96, 70],
        Tnt => [172, 70, 66],
        Obsidian | EnchantingTable => [44, 36, 60],
        Glowstone | LitFurnace | LitSmoker | LitBlastFurnace => [240, 200, 116],
        Glass => [190, 214, 220],
        _ => [130, 130, 132],
    }
}
