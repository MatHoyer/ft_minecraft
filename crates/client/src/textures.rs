use glam::IVec3;
use wgpu::util::DeviceExt;
use world::Block;

use crate::gpu::{self, Resource};

const SIZE: u32 = 16;
const MIP_LEVELS: u32 = SIZE.ilog2() + 1;

type Color = [u8; 3];

const GREEN: Color = [92, 150, 60];
const JUNGLE_GREEN: Color = [60, 150, 38];
const SWAMP_GREEN: Color = [86, 104, 52];
const SAVANNA_GREEN: Color = [172, 160, 78];
const DIRT: Color = [126, 90, 60];
const STONE: Color = [124, 124, 126];
const SAND: Color = [218, 204, 152];
const RED_SAND: Color = [196, 110, 54];

/// Blocks have three images: top, side and bottom. Creatures come after.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Around,
    Bottom,
}
const SIDES: [Side; 3] = [Side::Top, Side::Around, Side::Bottom];

/// Images for the bodies of players and monsters.
#[derive(Clone, Copy)]
pub enum Skin {
    Face,
    Hair,
    Arm,
    Shirt,
    Trousers,
    ZombieFace,
    ZombieArm,
    ZombieShirt,
    CreeperFace,
    CreeperBody,
    White,
}

impl Skin {
    const ALL: [Self; 11] = [
        Self::Face,
        Self::Hair,
        Self::Arm,
        Self::Shirt,
        Self::Trousers,
        Self::ZombieFace,
        Self::ZombieArm,
        Self::ZombieShirt,
        Self::CreeperFace,
        Self::CreeperBody,
        Self::White,
    ];

    /// Its layer in the texture array.
    pub fn layer(self) -> u8 {
        (Block::ALL.len() * SIDES.len()) as u8 + self as u8
    }
}

/// The layer, in the texture array, of the side of `block` that faces `out`.
pub fn block_layer(block: Block, out: IVec3) -> u8 {
    let side = match out.y {
        1 => Side::Top,
        0 => Side::Around,
        _ => Side::Bottom,
    };
    block as u8 * SIDES.len() as u8 + side as u8
}

/// All block textures, ready to be used by shaders.
pub struct BlockTextures {
    pub layout: wgpu::BindGroupLayout,
    pub bindings: wgpu::BindGroup,
}

impl BlockTextures {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        // Up close, keep the pixels sharp for the blocky look.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let textures = create_texture_array(device, queue);
        let resources = [
            Resource::TextureArray(&textures),
            Resource::Sampler(&sampler),
        ];
        let (layout, bindings) = gpu::bind(device, "blocks", &resources);
        Self { layout, bindings }
    }
}

fn create_texture_array(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let paint = |pixel: &dyn Fn(i32, i32) -> [u8; 4]| -> Vec<[u8; 4]> {
        (0..(SIZE * SIZE) as i32)
            .map(|i| pixel(i % SIZE as i32, i / SIZE as i32))
            .collect()
    };
    let blocks = Block::ALL
        .into_iter()
        .flat_map(|block| SIDES.map(|side| paint(&|x, y| paint_block(block, side, x, y))));
    let skins = Skin::ALL
        .into_iter()
        .map(|skin| paint(&|x, y| opaque(paint_skin(skin, x, y))));
    let mut pixels: Vec<u8> = Vec::new();
    let mut layers = 0;
    for mut image in blocks.chain(skins) {
        layers += 1;
        pixels.extend(image.as_flattened());
        // Smaller and smaller copies, used far away. Without them the ground flickers.
        for size in (1..MIP_LEVELS).map(|level| SIZE >> level) {
            image = halve(&image, size as usize);
            pixels.extend(image.as_flattened());
        }
    }
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("blocks"),
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: layers,
                },
                mip_level_count: MIP_LEVELS,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            Default::default(),
            &pixels,
        )
        .create_view(&Default::default())
}

/// Averages each square of 4 pixels. `size` is the width of the result.
fn halve(image: &[[u8; 4]], size: usize) -> Vec<[u8; 4]> {
    (0..size * size)
        .map(|i| {
            let corner = i / size * 2 * size * 2 + i % size * 2;
            let square = [0, 1, size * 2, size * 2 + 1].map(|offset| image[corner + offset]);
            std::array::from_fn(|channel| {
                let sum: u32 = square.iter().map(|pixel| pixel[channel] as u32).sum();
                // Leaves have holes: without this, far trees would vanish.
                let boost = if channel == 3 { 5 } else { 4 };
                (sum * boost / 16).min(255) as u8
            })
        })
        .collect()
}

fn opaque([r, g, b]: Color) -> [u8; 4] {
    [r, g, b, 255]
}

/// 0 to 1, always the same for a given pixel.
fn random(x: i32, y: i32, salt: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ salt;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

fn shade(color: Color, factor: f32) -> Color {
    color.map(|channel| (channel as f32 * factor).clamp(0.0, 255.0) as u8)
}

/// Uneven color: `amount` is how much the brightness changes.
fn rough(color: Color, x: i32, y: i32, amount: f32) -> Color {
    let fine = random(x, y, 1) - 0.5;
    let patches = random(x / 3, y / 2, 2) - 0.5;
    shade(color, 1.0 + (fine + patches * 0.6) * amount)
}

fn paint_block(block: Block, side: Side, x: i32, y: i32) -> [u8; 4] {
    use Block::*;
    let grass = |green: Color| {
        let depth = 3 + (random(x, 0, 3) * 3.0) as i32;
        match side {
            Side::Top => rough(green, x, y, 0.3),
            Side::Around if y < depth => rough(green, x, y, 0.3),
            _ => rough(DIRT, x, y, 0.35),
        }
    };
    let ore = |color: Color| {
        let spots = [(3, 3), (10, 2), (6, 8), (12, 9), (3, 12), (9, 13)];
        let in_spot = spots.iter().any(|(sx, sy)| {
            let distance = (x - sx).pow(2) + (y - sy).pow(2);
            distance < 3 || distance < 6 && random(x, y, 4) > 0.6
        });
        if in_spot {
            shade(color, 0.8 + 0.45 * random(x, y, 5))
        } else {
            rough(STONE, x, y, 0.25)
        }
    };
    let log = |bark: Color, wood: Color| {
        let ring = (x * 2 - 15).abs().max((y * 2 - 15).abs());
        match side {
            Side::Around => shade(
                bark,
                0.75 + 0.35 * random(x, y / 5, 6) + 0.1 * random(x, y, 7),
            ),
            _ if ring > 13 => rough(bark, x, y, 0.2),
            _ => shade(wood, if ring % 4 == 1 { 0.82 } else { 1.0 }),
        }
    };
    let leaves = |green: Color, holes: f32| {
        let [r, g, b] = shade(green, 0.65 + 0.6 * random(x, y, 8));
        [r, g, b, if random(x, y, 9) < holes { 0 } else { 255 }]
    };
    match block {
        Air => [0; 4],
        Water => [38, 92, 168, 255],
        Stone => opaque(rough(STONE, x, y, 0.25)),
        Dirt => opaque(rough(DIRT, x, y, 0.35)),
        Grass => opaque(grass(GREEN)),
        JungleGrass => opaque(grass(JUNGLE_GREEN)),
        SwampGrass => opaque(grass(SWAMP_GREEN)),
        SavannaGrass => opaque(grass(SAVANNA_GREEN)),
        Mud => opaque(rough([78, 66, 54], x, y, 0.3)),
        Sand => opaque(rough(SAND, x, y, 0.12)),
        Sandstone => opaque(rough(
            shade(SAND, if y % 5 == 4 { 0.8 } else { 0.95 }),
            x,
            y,
            0.08,
        )),
        RedSand => opaque(rough(RED_SAND, x, y, 0.15)),
        RedClay => opaque(rough([150, 66, 44], x, y, 0.12)),
        OrangeClay => opaque(rough([184, 98, 46], x, y, 0.12)),
        PaleClay => opaque(rough([212, 176, 148], x, y, 0.1)),
        Snow => opaque(rough([240, 244, 250], x, y, 0.05)),
        CoalOre => opaque(ore([42, 42, 44])),
        IronOre => opaque(ore([214, 170, 140])),
        GoldOre => opaque(ore([250, 214, 70])),
        DiamondOre => opaque(ore([90, 226, 226])),
        OakLog => opaque(log([112, 86, 54], [182, 146, 92])),
        JungleLog => opaque(log([92, 76, 40], [170, 126, 90])),
        SequoiaLog => opaque(log([124, 62, 40], [190, 112, 78])),
        AcaciaLog => opaque(log([118, 110, 100], [190, 104, 58])),
        OakLeaves => leaves([74, 128, 44], 0.2),
        JungleLeaves => leaves([46, 132, 30], 0.12),
        SequoiaLeaves => leaves([48, 92, 58], 0.22),
        AcaciaLeaves => leaves([116, 136, 48], 0.3),
        Cactus => opaque(match side {
            Side::Around if x % 4 == 1 => [40, 84, 30],
            Side::Around if x % 4 == 3 && y % 4 == 2 => [220, 220, 180],
            _ => rough([70, 130, 50], x, y, 0.15),
        }),
        TallGrass => blades(shade(GREEN, 1.05), x, y, 13),
        DryGrass => blades(SAVANNA_GREEN, x, y, 14),
        Fern => blades([58, 128, 52], x, y, 11),
        RedFlower => flower([214, 48, 40], x, y),
        YellowFlower => flower([246, 214, 56], x, y),
        BlueFlower => flower([88, 120, 226], x, y),
        RedMushroom => mushroom([200, 44, 36], x, y),
        BrownMushroom => mushroom([150, 112, 80], x, y),
        DeadBush => {
            // Branches going up and outward from the root.
            let (from_center, height) = ((x * 2 - 15).abs(), 15 - y);
            let branch = (from_center - height).abs() < 2
                || from_center < 2 && height < 9
                || (from_center - height * 2).abs() < 2 && height < 7;
            [122, 86, 46, if branch { 255 } else { 0 }]
        }
    }
}

fn blades(green: Color, x: i32, y: i32, tallest: i32) -> [u8; 4] {
    let height = (random(x, 0, 10) * tallest as f32) as i32 + 2;
    let [r, g, b] = shade(green, 1.15 - y as f32 * 0.035);
    let visible = 15 - y < height && random(x, 1, 11) > 0.25;
    [r, g, b, if visible { 255 } else { 0 }]
}

fn flower(petals: Color, x: i32, y: i32) -> [u8; 4] {
    let distance = (x - 7).pow(2) + (y - 5).pow(2);
    match (x, y) {
        _ if distance < 2 => [250, 226, 120, 255],
        _ if distance < 9 && (x - 7).abs() != (y - 5).abs() + 1 => opaque(petals),
        (7, 6..) | (8 | 9, 11) | (5 | 6, 13) => [60, 120, 40, 255],
        _ => [60, 120, 40, 0],
    }
}

fn mushroom(cap: Color, x: i32, y: i32) -> [u8; 4] {
    match (x, y) {
        (5 | 10, 9) if cap[0] > 180 => [240, 236, 226, 255],
        (6..=9, 7) | (4..=11, 8..=10) => opaque(cap),
        (7 | 8, 11..) => [226, 216, 196, 255],
        _ => [226, 216, 196, 0],
    }
}

fn paint_skin(skin: Skin, x: i32, y: i32) -> Color {
    let face = |color: Color, white: Color, eyes: Color, mouth: Color| match (x, y) {
        (2 | 3 | 12 | 13, 7 | 8) => white,
        (4 | 5 | 10 | 11, 7 | 8) => eyes,
        (6..=9, 11 | 12) => mouth,
        _ => rough(color, x, y, 0.1),
    };
    match skin {
        Skin::Face if y < 4 => rough([70, 44, 24], x, y, 0.3),
        Skin::Face => face([224, 172, 136], [255; 3], [60, 70, 160], [160, 96, 76]),
        Skin::Hair => rough([70, 44, 24], x, y, 0.3),
        Skin::Arm => rough([224, 172, 136], x, y, 0.08),
        Skin::Shirt => rough([30, 150, 160], x, y, 0.12),
        Skin::Trousers if y > 12 => [70, 70, 74],
        Skin::Trousers => rough([58, 60, 150], x, y, 0.12),
        Skin::ZombieFace => face([84, 134, 70], [20; 3], [10; 3], [50, 80, 44]),
        Skin::ZombieArm => rough([84, 134, 70], x, y, 0.2),
        Skin::ZombieShirt => rough([34, 100, 110], x, y, 0.35),
        Skin::CreeperFace => match (x, y) {
            (3..=5 | 10..=12, 4..=6) | (6..=9, 7..=11) | (5 | 10, 9..=13) => [14, 20, 14],
            _ => rough([88, 176, 76], x, y, 0.4),
        },
        Skin::CreeperBody => rough([88, 176, 76], x, y, 0.4),
        Skin::White => [255; 3],
    }
}
