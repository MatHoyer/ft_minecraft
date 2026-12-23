use glam::IVec3;
use std::sync::LazyLock;
use wgpu::util::DeviceExt;
use world::{Block, COLORS, Dyed, Effect, Tool};

use crate::{
    font,
    gpu::{self, Resource},
};

pub const SIZE: u32 = 16;
/// Images for what maps show, after all the others. See map.rs.
pub const MAP_TILES: usize = 64;
const MIP_LEVELS: u32 = SIZE.ilog2() + 1;

pub type Color = [u8; 3];

const GREEN: Color = [108, 148, 82];
const JUNGLE_GREEN: Color = [88, 142, 72];
const SWAMP_GREEN: Color = [98, 112, 70];
const SAVANNA_GREEN: Color = [168, 158, 98];
const DIRT: Color = [134, 104, 78];
const STONE: Color = [130, 130, 132];
const SAND: Color = [216, 204, 164];
const RED_SAND: Color = [190, 124, 82];

/// Blocks have three images: top, side and bottom. Creatures come after.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Around,
    Bottom,
}
const SIDES: [Side; 3] = [Side::Top, Side::Around, Side::Bottom];

/// The different images of blocks, and which one goes on each side of each block.
/// Those that are the same are only there once.
struct Painted {
    images: Vec<Vec<[u8; 4]>>,
    layers: Vec<[u16; 3]>,
}

static PAINTED: LazyLock<Painted> = LazyLock::new(|| {
    let mut images: Vec<Vec<[u8; 4]>> = Vec::new();
    let mut paint_side = |block, side| {
        let image = paint(&|x, y| paint_block(block, side, x, y));
        let same = images.iter().position(|other| *other == image);
        same.unwrap_or_else(|| {
            images.push(image);
            images.len() - 1
        }) as u16
    };
    let layers = Block::ALL.map(|block| {
        // The other states only differ by their shape.
        let shown = match block {
            Block::OffRedstoneTorch | Block::LitRedstoneLamp => block,
            // Seen from above, each its way.
            _ if block.is_rail() => block,
            // A skull in hand is seen from closer.
            _ if block.base() == Block::WitherSkull => block,
            // Pods change color.
            _ if block.is_cocoa() => block.facing_to(IVec3::Z),
            // Their front is on another image.
            Block::DispenserUp | Block::DispenserDown => block,
            Block::DropperUp | Block::DropperDown => block,
            Block::BarrelUp | Block::BarrelDown | Block::LoadedCrossbow => block,
            _ => block.base(),
        };
        SIDES.map(|side| paint_side(shown, side))
    });
    Painted {
        images,
        layers: layers.to_vec(),
    }
});

fn paint(pixel: &dyn Fn(i32, i32) -> [u8; 4]) -> Vec<[u8; 4]> {
    (0..(SIZE * SIZE) as i32)
        .map(|i| pixel(i % SIZE as i32, i / SIZE as i32))
        .collect()
}

/// Images for the bodies of players and monsters.
#[derive(Clone, Copy, PartialEq)]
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
    SheepFace,
    ShornSheep,
    CowFace,
    CowHide,
    PigFace,
    PigHide,
    WolfFace,
    AngryWolfFace,
    WolfHide,
    Armor,
    SkeletonFace,
    WitherFace,
    WitherHide,
    WitherSkullFace,
    Bones,
    Ribs,
    SpiderFace,
    SpiderHide,
    EndermanFace,
    EndermanHide,
    PiglinFace,
    PiglinHide,
    GhastFace,
    GhastOpenFace,
    GhastHide,
    BlazeFace,
    BlazeHide,
    SlimeFace,
    SlimeHide,
    DragonFace,
    DragonHide,
    DragonWing,
    DragonFin,
    Crystal,
    VillagerFace,
    VillagerHead,
    /// White: tinted for each job.
    Robe,
    GolemFace,
    GolemHide,
    HuskFace,
    HuskHide,
    HuskShirt,
    /// Drawn over a block that is being broken.
    Cracks1,
    Cracks2,
    Cracks3,
    Cracks4,
}

impl Skin {
    const ALL: [Self; 57] = [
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
        Self::SheepFace,
        Self::ShornSheep,
        Self::CowFace,
        Self::CowHide,
        Self::PigFace,
        Self::PigHide,
        Self::WolfFace,
        Self::AngryWolfFace,
        Self::WolfHide,
        Self::Armor,
        Self::SkeletonFace,
        Self::WitherFace,
        Self::WitherHide,
        Self::WitherSkullFace,
        Self::Bones,
        Self::Ribs,
        Self::SpiderFace,
        Self::SpiderHide,
        Self::EndermanFace,
        Self::EndermanHide,
        Self::PiglinFace,
        Self::PiglinHide,
        Self::GhastFace,
        Self::GhastOpenFace,
        Self::GhastHide,
        Self::BlazeFace,
        Self::BlazeHide,
        Self::SlimeFace,
        Self::SlimeHide,
        Self::DragonFace,
        Self::DragonHide,
        Self::DragonWing,
        Self::DragonFin,
        Self::Crystal,
        Self::VillagerFace,
        Self::VillagerHead,
        Self::Robe,
        Self::GolemFace,
        Self::GolemHide,
        Self::HuskFace,
        Self::HuskHide,
        Self::HuskShirt,
        Self::Cracks1,
        Self::Cracks2,
        Self::Cracks3,
        Self::Cracks4,
    ];
    pub const CRACKS: [Self; 4] = [Self::Cracks1, Self::Cracks2, Self::Cracks3, Self::Cracks4];

    /// Its layer in the texture array.
    pub fn layer(self) -> u16 {
        PAINTED.images.len() as u16 + self as u16
    }
}

/// The layer, in the texture array, of the side of `block` that faces `out`.
pub fn block_layer(block: Block, out: IVec3) -> u16 {
    let side = match out.y {
        1 => Side::Top,
        // Only the front of what can be turned is special.
        0 if block.turn().is_some() && block.facing() != out => Side::Top,
        0 => Side::Around,
        _ => Side::Bottom,
    };
    PAINTED.layers[block as usize][side as usize]
}

/// The layer of a letter: in the top left corner, `LETTER_WIDTH` pixels wide.
pub fn letter_layer(letter: char) -> u16 {
    (PAINTED.images.len() + Skin::ALL.len()) as u16 + font::cell(letter) as u16
}

/// The layer of a part of the map.
pub fn map_layer(tile: usize) -> u16 {
    (PAINTED.images.len() + Skin::ALL.len() + font::letters().count() + tile) as u16
}

/// What we ask of the graphics card: by default it only takes 256 images.
pub fn limits() -> wgpu::Limits {
    let defaults = wgpu::Limits::default();
    let images = map_layer(MAP_TILES) as u32;
    wgpu::Limits {
        max_texture_array_layers: images.max(defaults.max_texture_array_layers),
        ..defaults
    }
}

/// All block textures, ready to be used by shaders.
pub struct BlockTextures {
    pub layout: wgpu::BindGroupLayout,
    pub bindings: wgpu::BindGroup,
    images: wgpu::Texture,
    /// What the images of `DIALS` show now, in parts of a turn.
    dials: [u8; 2],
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
        Self {
            layout,
            bindings,
            images: textures.texture().clone(),
            dials: [0; 2],
        }
    }

    /// Paints compasses and clocks again when they move: everywhere at once, in
    /// pockets, in hands and on walls.
    pub fn turn_dials(&mut self, queue: &wgpu::Queue, angles: [f32; 2]) {
        const STEPS: f32 = 64.0;
        for (i, block) in DIALS.into_iter().enumerate() {
            let turns = (angles[i] / std::f32::consts::TAU).rem_euclid(1.0);
            let step = (turns * STEPS).round() as u8 % STEPS as u8;
            if step == self.dials[i] {
                continue;
            }
            self.dials[i] = step;
            let angle = step as f32 / STEPS * std::f32::consts::TAU;
            let mut image = paint(&|x, y| paint_dial(block, angle, x, y));
            for level in 0..MIP_LEVELS {
                if level > 0 {
                    image = halve(&image, (SIZE >> level) as usize);
                }
                self.repaint(queue, block_layer(block, IVec3::Y), level, &image);
            }
        }
    }

    pub fn repaint(&self, queue: &wgpu::Queue, layer: u16, level: u32, image: &[[u8; 4]]) {
        let size = SIZE >> level;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.images,
                mip_level: level,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            image.as_flattened(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
    }
}

fn create_texture_array(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let skins =
        Skin::ALL
            .into_iter()
            .map(|skin| match Skin::CRACKS.iter().position(|c| *c == skin) {
                Some(stage) => paint(&|x, y| paint_cracks(stage, x, y)),
                None => paint(&|x, y| opaque(paint_skin(skin, x, y))),
            });
    let letters = font::letters().map(|columns| {
        paint(&|x, y| {
            let is_ink = columns
                .get(x as usize)
                .is_some_and(|c| y < 8 && c >> y & 1 == 1);
            [255, 255, 255, is_ink as u8 * 255]
        })
    });
    let map = (0..MAP_TILES).map(|_| paint(&|_, _| [0; 4]));
    let mut pixels: Vec<u8> = Vec::new();
    let mut layers = 0;
    for mut image in PAINTED
        .images
        .iter()
        .cloned()
        .chain(skins)
        .chain(letters)
        .chain(map)
    {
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

/// Their images change, see `BlockTextures::turn_dials`.
const DIALS: [Block; 2] = [Block::Compass, Block::Clock];

/// Pointing at `angle`, from the top, clockwise. Its outline never changes.
fn paint_dial(block: Block, angle: f32, x: i32, y: i32) -> [u8; 4] {
    let from = glam::Vec2::new(x as f32, y as f32) - 7.5;
    let ahead = glam::Vec2::new(angle.sin(), -angle.cos());
    let (along, aside) = (from.dot(ahead), from.perp_dot(ahead).abs());
    let is_clock = block == Block::Clock;
    match from.length() {
        7.6.. => [0; 4],
        5.8.. if is_clock => opaque(rough([232, 190, 84], x, y, 0.16)),
        5.8.. => opaque(rough([150, 152, 160], x, y, 0.16)),
        // Day on one side, night on the other: the top is now.
        _ if is_clock => opaque(match (along, aside) {
            (2.0..5.0, ..1.6) => [250, 224, 124],
            (-5.0..-2.0, ..1.3) => [226, 228, 238],
            (0.0.., _) => [124, 172, 216],
            _ => [44, 48, 88],
        }),
        _ => opaque(match (along, aside) {
            (-0.8..0.8, ..0.8) => [70, 70, 78],
            (0.0..5.4, ..0.9) => [206, 62, 54],
            (-4.0..0.0, ..0.9) => [120, 122, 132],
            _ => [222, 216, 200],
        }),
    }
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

/// Like `random`, but in soft patches of 4 pixels. The edges of the image match.
fn soft(x: i32, y: i32, salt: u32) -> f32 {
    let corner = |i: i32, j: i32| random((x / 4 + i) % 4, (y / 4 + j) % 4, salt);
    let part = |v: i32| (v % 4) as f32 / 4.0;
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let above = mix(corner(0, 0), corner(1, 0), part(x));
    let below = mix(corner(0, 1), corner(1, 1), part(x));
    mix(above, below, part(y))
}

/// Uneven color: `amount` is how much the brightness changes.
fn rough(color: Color, x: i32, y: i32, amount: f32) -> Color {
    // Mostly patches: with a different brightness on every pixel, it looks like static.
    let light = (soft(x, y, 2) - 0.5) * 0.7 + (random(x, y, 1) - 0.5) * 0.3;
    shade(color, 1.0 + light * amount)
}

/// From above: `y` goes toward +z.
fn rail(block: Block, ends: [IVec3; 2], x: i32, y: i32) -> [u8; 4] {
    let is_powered = block.base() == Block::PoweredRail;
    let sides = ends[0].with_y(0) + ends[1].with_y(0);
    // How far on the side, and how far along.
    let (across, along) = if sides != IVec3::ZERO {
        // Around the corner between the two sides.
        let corner = glam::Vec2::new(sides.x as f32, sides.z as f32) * 8.0 + 8.0;
        let from = glam::Vec2::new(x as f32, y as f32) + 0.5 - corner;
        let angle = from.y.abs().atan2(from.x.abs()) / std::f32::consts::FRAC_PI_2;
        (from.length() as i32, (angle * 12.0) as i32 + 1)
    } else if ends[0].x != 0 {
        (y, x)
    } else {
        (x, y)
    };
    let metal = if is_powered {
        [222, 178, 74]
    } else {
        [176, 176, 180]
    };
    let light = if block.is_on() {
        [236, 64, 48]
    } else {
        [104, 40, 36]
    };
    // A plate in the middle, with a light on it.
    let is_plate = block.base() == Block::DetectorRail && (4..12).contains(&along);
    match across {
        6..=9 if is_plate && (6..10).contains(&along) => opaque(rough(light, x, y, 0.1)),
        5..=10 if is_plate => opaque(rough([142, 142, 146], x, y, 0.1)),
        3 | 12 => opaque(rough(metal, x, y, 0.15)),
        7 | 8 if is_powered => opaque(rough(light, x, y, 0.1)),
        1..=14 if matches!(along % 4, 1 | 2) => opaque(rough([124, 92, 58], x, y, 0.2)),
        _ => [0; 4],
    }
}

fn paint_block(block: Block, side: Side, x: i32, y: i32) -> [u8; 4] {
    use Block::*;
    let color = block.color().map_or([0; 3], |color| COLORS[color].light);
    if let Some(ends) = block.rail_ends() {
        return rail(block, ends, x, y);
    }
    if block.base() == Cake {
        let is_cherry = [(4, 4), (11, 5), (7, 8), (4, 12), (12, 11)]
            .iter()
            .any(|(a, b)| (x - a).abs() + (y - b).abs() < 2);
        // The icing runs down a bit.
        let icing = 10 + (random(x / 2, 0, 3) * 2.5) as i32;
        return match side {
            Side::Top if is_cherry => opaque(rough([206, 52, 48], x, y, 0.15)),
            Side::Top => opaque(rough([246, 240, 230], x, y, 0.05)),
            // What is around it is for the one in hands.
            Side::Around if y < 8 || !(1..15).contains(&x) => [0; 4],
            Side::Around if y < icing => opaque(rough([246, 240, 230], x, y, 0.05)),
            _ => opaque(rough([172, 108, 58], x, y, 0.2)),
        };
    }
    if block.is_sign() {
        let is_board = (2..10).contains(&y) && (1..15).contains(&x);
        let is_line = (y == 4 || y == 7) && (3..13).contains(&x);
        let is_post = (7..9).contains(&x) && y >= 10;
        let light = if is_line { 0.6 } else { 1.0 };
        let color = rough(shade([178, 142, 92], light), x, y, 0.12);
        return [
            color[0],
            color[1],
            color[2],
            (is_board || is_post) as u8 * 255,
        ];
    }
    if block.is_trapdoor() {
        // Two by two holes, in a frame.
        let (a, b) = (x.min(15 - x), y.min(15 - y));
        let is_frame = a < 3 || b < 3 || a > 6 || b > 6;
        let is_edge = a == 0 || b == 0;
        let light = if is_edge { 0.86 } else { 1.0 };
        return match (side, block) {
            (Side::Around, Trapdoor) if !is_frame && a > 3 && b > 3 => [0; 4],
            (_, Trapdoor) => opaque(rough(shade([164, 128, 84], light), x, y / 4 * 4, 0.14)),
            (Side::Around, _) if (a, b) == (2, 2) => opaque([150, 152, 156]),
            _ => opaque(rough(shade([204, 204, 206], light), x, y, 0.08)),
        };
    }
    if let Some((dyed, color)) = block.dyed() {
        let light = COLORS[color].light;
        let is_edge = matches!(x, 0 | 15) || matches!(y, 0 | 15);
        return opaque(match dyed {
            Dyed::Terracotta => {
                let clay: Color = [154, 96, 70];
                let mixed = std::array::from_fn(|i| ((light[i] as u16 + clay[i] as u16) / 2) as u8);
                rough(shade(mixed, 0.92), x, y, 0.08)
            }
            Dyed::Powder => rough(light, x, y, 0.2),
            Dyed::Concrete => rough(shade(light, 0.94), x, y, 0.03),
            // In hands. In the world, see water.wgsl.
            Dyed::Glass | Dyed::Pane if is_edge => shade(light, 0.86),
            Dyed::Glass | Dyed::Pane if (x + y) % 11 < 2 => shade(light, 1.16),
            Dyed::Glass | Dyed::Pane => light,
        });
    }
    if matches!(block, Lantern | Chain) {
        let is_link = matches!(x, 7 | 8) && (block == Chain || y < 7);
        let is_cap = (6..10).contains(&x) && (7..9).contains(&y);
        let is_edge = matches!(x, 5 | 10) || matches!(y, 9 | 15);
        let is_body = (5..11).contains(&x) && y > 8;
        let iron = opaque(rough([84, 88, 100], x, y, 0.14));
        return match side {
            Side::Around if is_link => {
                let light = if y % 4 == 3 { 0.6 } else { 1.0 };
                opaque(rough(shade([92, 96, 108], light), x, y, 0.1))
            }
            Side::Around if block == Chain || !is_cap && !is_body => [0; 4],
            Side::Around if is_body && !is_edge => {
                let is_flame = matches!(x, 7 | 8) && (11..15).contains(&y);
                opaque(if is_flame {
                    [255, 238, 176]
                } else {
                    [244, 184, 92]
                })
            }
            _ => iron,
        };
    }
    if matches!(block, GlassPane | IronBars) {
        let is_bar = x % 5 == 2 || x % 5 == 3 && y % 15 == 0 || matches!(y, 0 | 15);
        return match (block, side) {
            (GlassPane, Side::Around) => paint_block(Glass, side, x, y),
            (GlassPane, _) => opaque([206, 228, 232]),
            (_, Side::Around) if !is_bar => [0; 4],
            _ => opaque(rough([172, 174, 180], x, y, 0.16)),
        };
    }
    if block.is_cocoa() {
        let color = match block {
            _ if side == Side::Around && y < 4 => [116, 128, 66],
            CocoaGreen => [134, 152, 78],
            CocoaYellow => [186, 150, 74],
            _ => [156, 100, 62],
        };
        // Ribs, from top to bottom.
        let light = if x % 3 == 0 { 0.88 } else { 1.0 };
        return opaque(rough(shade(color, light), x, y, 0.16));
    }
    if block == Hopper && side != Side::Around {
        return opaque(rough([84, 86, 92], x, y, 0.14));
    }
    if block.is_anvil() && side != Side::Around {
        let cracks = match block.base() {
            Anvil => 0.0,
            ChippedAnvil => 0.12,
            _ => 0.26,
        };
        let is_crack = random(x / 2, y / 2, 63) < cracks;
        let color = if is_crack { [48, 48, 54] } else { [74, 74, 80] };
        return opaque(rough(color, x, y, 0.12));
    }
    if block == BrewingStand && side != Side::Around {
        let is_rod = (7..9).contains(&x);
        let color = if is_rod {
            [240, 190, 84]
        } else {
            [122, 122, 124]
        };
        return opaque(rough(color, x, y, 0.2));
    }
    if block.is_chorus() && side != Side::Around {
        let is_flower = block == ChorusFlower;
        let color = match (soft(x, y, 51), is_flower) {
            (0.62.., true) => [236, 226, 236],
            (_, true) => [166, 128, 168],
            (0.66.., _) => [138, 104, 142],
            _ => [98, 66, 104],
        };
        return opaque(rough(color, x, y, 0.2));
    }
    if block == Campfire {
        // In the world, only the bark is used.
        let bark = opaque(rough([112, 88, 62], x / 3, y, 0.2));
        let is_log = y > 11 || y > 8 && !(3..13).contains(&x);
        let is_end = matches!(x, 1..4 | 12..15) && y > 11;
        return match side {
            Side::Around if is_end => opaque(rough([184, 154, 108], x, y, 0.1)),
            Side::Around if is_log => bark,
            Side::Around if (3..13).contains(&x) => paint_block(Fire, side, x, y + 4),
            Side::Around => [0; 4],
            _ => bark,
        };
    }
    if block == EndRod {
        return match (side, x, y) {
            (Side::Around, 7 | 8, 1..14) => opaque([244, 236, 226]),
            (Side::Around, 5..11, 14 | 15) => opaque(rough([150, 118, 150], x, y, 0.12)),
            (Side::Around, ..) => [0; 4],
            _ => opaque(rough([240, 230, 222], x, y, 0.06)),
        };
    }
    if block.is_shaped() && block.base() != WitherSkull {
        // What it looks like from the side: in the world, it has its material.
        let is_there = match block {
            _ if block.is_wall() => y > 3 || (4..12).contains(&x),
            Fence | NetherBrickFence => matches!(x, 2..5 | 11..14) || matches!(y, 3..6 | 9..12),
            FenceGate => {
                matches!(x, 1..3 | 13..15) && y > 2
                    || matches!(y, 4..6 | 11..13) && (1..15).contains(&x)
                    || matches!(x, 6..10) && matches!(y, 6..11)
            }
            Anvil | ChippedAnvil | DamagedAnvil => match y {
                3..7 => true,
                7..11 => (5..11).contains(&x),
                11..14 => (3..13).contains(&x),
                _ => false,
            },
            ChorusPlant => (5..11).contains(&x) || (9..13).contains(&y) && x < 11,
            ChorusFlower => (2..14).contains(&x) && (2..14).contains(&y),
            BrewingStand => {
                (7..9).contains(&x) && y > 1 || y > 12 && (1..15).contains(&x) && x % 7 != 0
            }
            Hopper => match y {
                2..8 => (1..15).contains(&x),
                8..12 => (4..12).contains(&x),
                12..15 => (6..10).contains(&x),
                _ => false,
            },
            Ladder => matches!(x, 2..4 | 12..14) || y % 4 == 1 && (1..15).contains(&x),
            _ if block.facing_to(IVec3::X) != block => y > 7 || x > 7,
            _ if block.is_carpet() || block == SnowLayer => (10..13).contains(&y),
            _ => (5..12).contains(&y),
        };
        let shown =
            if block.is_anvil() || matches!(block, BrewingStand | Hopper) || block.is_chorus() {
                Side::Top
            } else {
                Side::Around
            };
        let [r, g, b, _] = paint_block(block.material(), shown, x, y);
        return [r, g, b, if is_there { 255 } else { 0 }];
    }
    let grass = |green: Color| {
        let depth = 3 + (random(x, 0, 3) * 3.0) as i32;
        match side {
            Side::Top => rough(green, x, y, 0.3),
            Side::Around if y < depth => rough(green, x, y, 0.3),
            _ => rough(DIRT, x, y, 0.35),
        }
    };
    let in_spot = || {
        let spots = [(3, 3), (10, 2), (6, 8), (12, 9), (3, 12), (9, 13)];
        spots.iter().any(|(sx, sy)| {
            let distance = (x - sx).pow(2) + (y - sy).pow(2);
            distance < 3 || distance < 6 && random(x, y, 4) > 0.6
        })
    };
    let ore = |color: Color| {
        if in_spot() {
            shade(color, 0.9 + 0.2 * random(x, y, 5))
        } else {
            rough(STONE, x, y, 0.25)
        }
    };
    let log = |bark: Color, wood: Color| {
        let ring = (x * 2 - 15).abs().max((y * 2 - 15).abs());
        match side {
            Side::Around => shade(
                bark,
                0.86 + 0.18 * random(x, y / 5, 6) + 0.06 * random(x, y, 7),
            ),
            _ if ring > 13 => rough(bark, x, y, 0.2),
            _ => shade(wood, if ring % 4 == 1 { 0.9 } else { 1.0 }),
        }
    };
    let leaves = |green: Color, holes: f32| {
        let [r, g, b] = shade(green, 0.72 + 0.3 * soft(x, y, 8) + 0.22 * random(x, y, 7));
        // Holes of a few pixels: alone, they look like dots.
        let hole = soft(x, y, 9) * 0.7 + random(x, y, 10) * 0.3 < holes;
        [r, g, b, if hole { 0 } else { 255 }]
    };
    match block {
        Air => [0; 4],
        _ if block.is_water() => [38, 92, 168, 255],
        _ if block.is_lava() => {
            // Darker crusts on something bright.
            let heat = soft(x, y, 25) * 0.7 + soft(x + 2, y + 1, 26) * 0.3;
            let mix = |cold: f32, hot: f32| (cold + (hot - cold) * heat) as u8;
            [mix(178.0, 255.0), mix(56.0, 190.0), mix(22.0, 74.0), 255]
        }
        Bedrock => {
            let dark = soft(x, y, 32) > 0.5;
            opaque(rough(
                if dark { [56, 56, 58] } else { [104, 104, 106] },
                x,
                y,
                0.5,
            ))
        }
        StoneBrick | InfestedStoneBrick => {
            let shift = if y < 8 { 0 } else { 8 };
            let is_joint = y % 8 == 7 || (x + shift) % 16 == 15;
            let is_lit = y % 8 == 0 || (x + shift) % 16 == 0;
            let light = match (is_joint, is_lit) {
                (true, _) => 0.7,
                (_, true) => 1.08,
                _ => 0.96,
            };
            opaque(rough(shade(STONE, light), x, y, 0.12))
        }
        EndStone => {
            let hole = soft(x, y, 37) > 0.64;
            let color = if hole {
                [204, 206, 150]
            } else {
                [222, 224, 168]
            };
            opaque(rough(color, x, y, 0.14))
        }
        EndFrame | FullEndFrame => {
            let distance = (x * 2 - 15).abs().max((y * 2 - 15).abs());
            let is_pupil = (x * 2 - 15).abs() < 3;
            let color = match (side, distance) {
                (Side::Top, ..8) if block == FullEndFrame && is_pupil => [22, 36, 32],
                (Side::Top, ..8) if block == FullEndFrame => [112, 190, 124],
                (Side::Top, ..8) => [30, 46, 42],
                (Side::Top, _) => [92, 138, 112],
                (Side::Around, _) if y < 5 => [92, 138, 112],
                _ => [214, 216, 162],
            };
            opaque(rough(color, x, y, 0.16))
        }
        Purpur => {
            let is_line = x % 8 == 0 || y % 8 == 0;
            let light = if is_line { 0.86 } else { 1.0 };
            opaque(rough(shade([170, 126, 170], light), x, y, 0.14))
        }
        PurpurPillar => {
            let is_end = side != Side::Around && (x.min(15 - x).min(y.min(15 - y)) < 2);
            let is_groove = side == Side::Around && x % 4 == 0;
            let light = if is_end || is_groove { 0.84 } else { 1.02 };
            opaque(rough(shade([174, 130, 174], light), x, y, 0.12))
        }
        EndStoneBrick => {
            let shift = if y / 4 % 2 == 0 { 0 } else { 4 };
            let is_joint = y % 4 == 3 || (x + shift) % 8 == 7;
            let color = if is_joint {
                [196, 198, 144]
            } else {
                [224, 226, 172]
            };
            opaque(rough(color, x, y, 0.1))
        }
        EndPortal | EndGateway => {
            let star = random(x, y, 38);
            opaque(match star {
                0.95.. => [150, 226, 206],
                0.9..0.95 => [92, 108, 178],
                0.84..0.9 => [48, 74, 96],
                _ => rough([12, 14, 26], x, y, 0.4),
            })
        }
        DragonEgg => {
            let is_spot = soft(x, y, 39) > 0.66;
            let color = if is_spot { [92, 34, 122] } else { [22, 16, 28] };
            opaque(rough(color, x, y, 0.4))
        }
        Netherrack => {
            let light = 0.72 + soft(x, y, 33) * 0.35 + random(x / 2, y, 33) * 0.25;
            opaque(rough(shade([128, 58, 56], light), x, y, 0.3))
        }
        SoulSand => {
            let hole = [(4, 5), (11, 4), (7, 11), (13, 12)]
                .iter()
                .any(|(a, b)| (x - a).pow(2) + (y - b).pow(2) < 4);
            let color = if hole { [58, 44, 36] } else { [92, 72, 58] };
            opaque(rough(color, x, y, 0.25))
        }
        Clay => opaque(rough([160, 166, 178], x, y, 0.1)),
        Terracotta => opaque(rough([154, 96, 70], x, y, 0.1)),
        Bricks => {
            let shift = if y / 4 % 2 == 0 { 0 } else { 4 };
            let is_joint = y % 4 == 3 || (x + shift) % 8 == 7;
            let brick = random((x + shift) / 8, y / 4, 64);
            let color = if is_joint {
                [186, 174, 162]
            } else {
                shade([158, 88, 72], 0.9 + brick * 0.2)
            };
            opaque(rough(color, x, y, 0.1))
        }
        NetherBrick => {
            let shift = if y / 4 % 2 == 0 { 0 } else { 4 };
            let is_joint = y % 4 == 3 || (x + shift) % 8 == 7;
            let color = if is_joint { [30, 16, 20] } else { [58, 30, 36] };
            opaque(rough(color, x, y, 0.25))
        }
        Glowstone => {
            let heat = soft(x, y, 34) * 0.7 + random(x / 2, y / 2, 35) * 0.3;
            opaque(shade([255, 214, 138], 0.62 + heat * 0.5))
        }
        Spawner => {
            let is_bar = x % 5 == 0 || y % 5 == 0;
            let [r, g, b] = rough([52, 62, 74], x, y, 0.3);
            [r, g, b, if is_bar { 255 } else { 0 }]
        }
        Portal | PortalAlongZ => {
            let wave = ((x as f32 * 0.7 + (y as f32 * 0.5).sin() * 2.0).sin() + 1.0) / 2.0;
            let light = 0.55 + 0.35 * wave + 0.25 * soft(x, y, 36);
            opaque(shade([136, 62, 214], light))
        }
        Obsidian => {
            let shine = soft(x, y, 27);
            let color = if shine > 0.66 {
                [62, 46, 88]
            } else {
                [30, 24, 42]
            };
            opaque(rough(color, x, y, 0.4))
        }
        Fire => {
            let up = 15 - y;
            let tallest = 6.0 + 9.0 * soft(x, 3, 28) + 3.0 * random(x, 0, 29);
            let part = up as f32 / tallest;
            let is_there = part < 1.0 && random(x, y, 30) > part * part * 0.8;
            let color = match part {
                0.0..0.35 => [255, 226, 130],
                0.35..0.7 => [250, 164, 54],
                _ => [222, 92, 34],
            };
            let [r, g, b] = color;
            [r, g, b, if is_there { 255 } else { 0 }]
        }
        Tnt => {
            let red = rough([196, 72, 58], x, y, 0.14);
            // The letters, on a white band.
            const LETTERS: [&str; 3] = ["### #  # ###", " #  ## #  # ", " #  # ##  # "];
            let letter = LETTERS
                .get((y - 7) as usize)
                .and_then(|row| row.as_bytes().get((x - 2) as usize));
            opaque(match side {
                Side::Around if (5..11).contains(&y) => match letter {
                    Some(b'#') => [48, 44, 44],
                    _ => rough([232, 226, 216], x, y, 0.06),
                },
                Side::Around if x % 4 == 3 => shade(red, 0.86),
                Side::Top if (x - 7).pow(2) + (y - 7).pow(2) < 5 => [70, 66, 62],
                _ => red,
            })
        }
        Stone => opaque(rough(STONE, x, y, 0.25)),
        Dirt => opaque(rough(DIRT, x, y, 0.35)),
        Grass => opaque(grass(GREEN)),
        JungleGrass => opaque(grass(JUNGLE_GREEN)),
        SwampGrass => opaque(grass(SWAMP_GREEN)),
        SavannaGrass => opaque(grass(SAVANNA_GREEN)),
        Mud => opaque(rough([92, 80, 68], x, y, 0.3)),
        Sand => opaque(rough(SAND, x, y, 0.12)),
        Sandstone => opaque(rough(
            shade(SAND, if y % 5 == 4 { 0.88 } else { 0.96 }),
            x,
            y,
            0.08,
        )),
        RedSand => opaque(rough(RED_SAND, x, y, 0.15)),
        RedClay => opaque(rough([152, 88, 68], x, y, 0.12)),
        OrangeClay => opaque(rough([182, 118, 78], x, y, 0.12)),
        PaleClay => opaque(rough([208, 182, 160], x, y, 0.1)),
        Gravel => {
            // Small stones of different colors.
            let cell = random((x + y / 3) / 3, y / 3, 24);
            let edge = if y % 3 == 0 || (x + y / 3) % 3 == 0 {
                0.86
            } else {
                1.0
            };
            let color = if cell > 0.6 {
                [146, 136, 130]
            } else {
                [124, 122, 122]
            };
            opaque(rough(shade(color, edge * (0.88 + cell * 0.2)), x, y, 0.2))
        }
        Snow => opaque(rough([240, 244, 250], x, y, 0.05)),
        Ice | PackedIce => {
            // A few pale cracks across.
            let is_crack = (x * 2 + y).rem_euclid(16) == 3 && soft(x, y, 64) > 0.5
                || (x - y * 2).rem_euclid(16) == 9 && soft(x, y, 65) > 0.55;
            let color = match (block, is_crack) {
                (_, true) => [184, 212, 240],
                (Ice, _) => [164, 198, 234],
                _ => [136, 176, 224],
            };
            opaque(rough(color, x, y, 0.08))
        }
        CoalOre => opaque(ore([62, 62, 66])),
        IronOre => opaque(ore([204, 172, 148])),
        GoldOre => opaque(ore([232, 204, 104])),
        DiamondOre => opaque(ore([126, 208, 208])),
        LapisOre => opaque(ore([58, 88, 190])),
        RedstoneOre => opaque(ore([196, 48, 44])),
        NetherQuartzOre if in_spot() => opaque(shade([226, 214, 204], 0.9 + 0.2 * random(x, y, 5))),
        NetherQuartzOre => paint_block(Netherrack, side, x, y),
        QuartzBlock => {
            let is_edge = x == 0 || y == 0 || x == 15 || y == 15;
            let light = if is_edge { 0.93 } else { 1.0 };
            opaque(rough(shade([236, 230, 222], light), x, y, 0.05))
        }
        // The light alone below, all of it on the sides.
        Beacon => {
            let from_center = ((x * 2 - 15).abs()).max((y * 2 - 15).abs());
            opaque(match from_center {
                _ if side == Side::Bottom => rough([150, 236, 232], x, y, 0.12),
                0..8 => rough([190, 250, 246], x, y, 0.06),
                8..10 => [120, 206, 204],
                _ if y >= 13 => rough([44, 36, 60], x, y, 0.2),
                14.. => [214, 230, 234],
                _ => [146, 178, 190],
            })
        }
        // In hand, then on the ground: the face is in the middle of the bottom.
        WitherSkull | PlacedSkull => {
            let (across, down) = match block {
                WitherSkull => ((x - 2) * 2 / 3, (y - 3) * 2 / 3),
                _ => (x - 4, y - 8),
            };
            if block == WitherSkull && !((2..14).contains(&x) && (3..15).contains(&y)) {
                return [0; 4];
            }
            let is_face = block == WitherSkull || side == Side::Around;
            opaque(match (across, down) {
                (1 | 2 | 5 | 6, 3 | 4) if is_face => [20, 20, 22],
                (2..=5, 6) if is_face => [104, 102, 108],
                _ => rough([62, 60, 66], x, y, 0.25),
            })
        }
        // Two eyes over a mouth.
        Observer => {
            let is_eye = matches!(y, 4..=7) && matches!(x, 3..=5 | 10..=12);
            let is_mouth = matches!(y, 10..=11) && (4..=11).contains(&x);
            let is_edge = x == 0 || y == 0 || x == 15 || y == 15;
            opaque(match () {
                _ if is_eye || is_mouth => [52, 50, 54],
                _ if is_edge => rough([98, 98, 100], x, y, 0.15),
                _ => rough([134, 134, 136], x, y, 0.15),
            })
        }
        IronBlock | GoldBlock | DiamondBlock | EmeraldBlock | LapisBlock | RedstoneBlock
        | CoalBlock => {
            let color = match block {
                IronBlock => [214, 212, 210],
                GoldBlock => [236, 206, 104],
                EmeraldBlock => [88, 200, 126],
                LapisBlock => [64, 92, 182],
                RedstoneBlock => [180, 52, 44],
                CoalBlock => [44, 44, 48],
                _ => [128, 212, 210],
            };
            // Its edges are lit from the top left.
            let light = match (x.min(y), x.max(y)) {
                (0, _) => 1.1,
                (_, 15) => 0.82,
                _ => 1.0,
            };
            opaque(rough(shade(color, light), x, y, 0.05))
        }
        // Straws, held by two strings.
        HayBale => {
            let is_end = side != Side::Around;
            let is_string = !is_end && matches!(x, 3 | 4 | 11 | 12);
            if is_string {
                return opaque(rough([156, 62, 44], x, y, 0.15));
            }
            let light = match is_end {
                true => 0.86 + 0.3 * random(x, y, 61),
                false => 0.86 + 0.24 * random(x, y / 5, 62),
            };
            opaque(shade([206, 174, 78], light))
        }
        // The line on the ground, then what is in hand.
        Redstone if side != Side::Around => {
            opaque(shade([226, 52, 44], 0.8 + 0.3 * random(x, y, 41)))
        }
        Redstone => heap([196, 40, 36], x, y),
        RedstoneTorch | OffRedstoneTorch => match (x, y) {
            (7 | 8, 5 | 6) if block == RedstoneTorch => [255, 92, 72, 255],
            (7 | 8, 5 | 6) => [96, 36, 32, 255],
            (7, 7..) => [150, 116, 76, 255],
            (8, 7..) => [124, 94, 62, 255],
            _ => [150, 116, 76, 0],
        },
        RedstoneLamp | LitRedstoneLamp => {
            let is_frame = x == 0 || y == 0 || x == 15 || y == 15;
            let is_bar = (x - y).abs() < 2 || (x + y - 15).abs() < 2;
            let glass = match (block == LitRedstoneLamp, is_bar) {
                (true, true) => [238, 176, 104],
                (true, false) => [255, 224, 160],
                (false, true) => [92, 58, 40],
                (false, false) => [132, 88, 58],
            };
            opaque(rough(
                if is_frame { [84, 62, 50] } else { glass },
                x,
                y,
                0.12,
            ))
        }
        Lever => match (x + y, x - y) {
            _ if (4..12).contains(&x) && y > 11 => opaque(rough([126, 126, 128], x, y, 0.2)),
            (12..=22, 1..=2) => [150, 116, 76, 255],
            (12..=22, 0) => [124, 94, 62, 255],
            _ => [0; 4],
        },
        StoneButton if (4..12).contains(&x) && (6..11).contains(&y) => {
            let is_edge = y == 10 || x == 11;
            opaque(if is_edge {
                [74, 74, 78]
            } else {
                [186, 186, 190]
            })
        }
        StonePressurePlate if (1..15).contains(&x) && (9..12).contains(&y) => {
            let is_edge = y == 11 || x == 14;
            opaque(if is_edge {
                [74, 74, 78]
            } else {
                [186, 186, 190]
            })
        }
        StoneButton | StonePressurePlate => [0; 4],
        Comparator => match (x, y) {
            (3 | 12, 5 | 6) | (7 | 8, 9) => [255, 92, 72, 255],
            (3 | 12, 7..=9) => [150, 116, 76, 255],
            (1..=14, 10..=12) => opaque(rough([158, 158, 158], x, y, 0.15)),
            _ => [0; 4],
        },
        RedstoneRepeater => match (x, y) {
            (4 | 11, 5 | 6) => [255, 92, 72, 255],
            (4 | 11, 7..=9) => [150, 116, 76, 255],
            (5..=10, 10) => [196, 48, 44, 255],
            (1..=14, 10..=12) => opaque(rough([158, 158, 158], x, y, 0.15)),
            _ => [0; 4],
        },
        // The front, the sides and the back.
        StickyPiston => match side {
            // Slime all over the front.
            Side::Around if (2..14).contains(&x) && (2..14).contains(&y) => {
                opaque(rough([122, 190, 106], x, y, 0.2))
            }
            _ => paint_block(Piston, side, x, y),
        },
        Piston => match side {
            Side::Bottom => paint_block(Cobblestone, side, x, y),
            Side::Top if y > 3 => paint_block(Cobblestone, side, x, y),
            _ => {
                let is_corner = !(2..14).contains(&x) && !(2..14).contains(&y);
                let wood = rough([176, 142, 98], x, y / 4, 0.14);
                opaque(match (side, is_corner) {
                    (Side::Around, true) => [150, 150, 152],
                    _ if y == 0 || y == 15 || y == 3 && side == Side::Top => shade(wood, 0.8),
                    _ => wood,
                })
            }
        },
        SugarCane => {
            // Three stalks with joints.
            let stalk = [(3, 0), (8, 5), (12, 2)]
                .iter()
                .find(|(at, _)| (x - at).abs() < 2);
            let Some((at, shift)) = stalk else {
                return [0; 4];
            };
            if x - at == 1 && (y + shift) % 7 != 3 {
                return [0; 4];
            }
            let is_joint = (y + shift) % 7 == 3;
            let color = if is_joint {
                [188, 206, 140]
            } else {
                [134, 182, 98]
            };
            opaque(rough(color, x, y, 0.16))
        }
        Bookshelf if side == Side::Around => {
            let row = y % 8;
            if row == 0 || row == 7 {
                return opaque(rough([176, 142, 98], x, y / 4, 0.12));
            }
            const COVERS: [Color; 5] = [
                [142, 62, 56],
                [62, 92, 134],
                [78, 116, 70],
                [150, 118, 66],
                [98, 72, 116],
            ];
            // Not all of the same height.
            let book = x / 2 + y / 8 * 8;
            let is_gap = row == 1 && random(book, 0, 41) > 0.5 || x == 15 && row < 4;
            let cover = COVERS[(random(book, 0, 40) * 4.99) as usize];
            opaque(match is_gap {
                true => [54, 42, 32],
                false => rough(shade(cover, if x % 2 == 0 { 1.1 } else { 0.86 }), x, y, 0.1),
            })
        }
        Bookshelf => paint_block(Planks, side, x, y),
        EnchantingTable => {
            let distance = (x * 2 - 15).abs().max((y * 2 - 15).abs());
            let is_gem = (x * 2 - 15).abs() > 10 && (y * 2 - 15).abs() > 10;
            let color = match side {
                Side::Top if is_gem => [116, 214, 206],
                Side::Top if distance < 7 => [226, 216, 190],
                Side::Top => [164, 48, 52],
                Side::Around if y < 3 => [164, 48, 52],
                Side::Around if y < 6 && !(2..14).contains(&x) => [116, 214, 206],
                _ => return paint_block(Obsidian, side, x, y),
            };
            opaque(rough(color, x, y, 0.12))
        }
        OakLog => opaque(log([118, 96, 70], [180, 150, 106])),
        JungleLog => opaque(log([104, 90, 62], [168, 132, 102])),
        SequoiaLog => opaque(log([122, 82, 64], [182, 126, 100])),
        AcaciaLog => opaque(log([122, 114, 104], [184, 122, 84])),
        OakLeaves => leaves([96, 134, 72], 0.36),
        JungleLeaves => leaves([76, 128, 62], 0.32),
        SequoiaLeaves => leaves([72, 106, 78], 0.36),
        AcaciaLeaves => leaves([126, 140, 78], 0.4),
        Cactus => opaque(match side {
            Side::Around if x % 4 == 1 => [72, 108, 60],
            Side::Around if x % 4 == 3 && y % 4 == 2 => [196, 200, 164],
            _ => rough([92, 134, 76], x, y, 0.15),
        }),
        Farmland | WetFarmland => {
            let dirt = if block == Farmland {
                DIRT
            } else {
                shade(DIRT, 0.62)
            };
            let furrow = if side == Side::Top && y % 4 == 0 {
                0.74
            } else {
                1.0
            };
            let color = if side == Side::Top || y < 1 {
                dirt
            } else {
                DIRT
            };
            opaque(rough(shade(color, furrow), x, y, 0.25))
        }
        Pumpkin | CarvedPumpkin | JackOLantern => {
            let is_top = block == Pumpkin && side != Side::Around;
            let rib = if x % 5 == 0 { 0.82 } else { 1.0 };
            let light = rib * (1.04 - (x * 2 - 15).abs() as f32 * 0.012);
            let is_eye =
                matches!(y, 4..8) && (x * 2 - 15).abs() > 5 - (y - 4) && matches!(x, 2..7 | 9..14);
            let is_mouth = matches!(y, 10..13) && (2..14).contains(&x) && !(y == 10 && x % 4 < 2);
            let is_carved = block != Pumpkin && side == Side::Around;
            if is_carved && (is_eye || is_mouth) {
                let is_lit = block == JackOLantern;
                return opaque(if is_lit {
                    [255, 216, 110]
                } else {
                    [66, 38, 22]
                });
            }
            if is_top && (6..10).contains(&x) && (6..10).contains(&y) {
                return opaque(rough([112, 104, 56], x, y, 0.2));
            }
            opaque(rough(shade([216, 132, 46], light), x, y, 0.14))
        }
        Melon => {
            let is_stripe = match side {
                Side::Around => (x + (soft(x, y, 53) * 2.0) as i32) % 5 < 2,
                _ => ((x * 2 - 15).abs() + (y * 2 - 15).abs()) % 10 < 4,
            };
            let color = if is_stripe {
                [84, 124, 48]
            } else {
                [136, 164, 70]
            };
            opaque(rough(color, x, y, 0.2))
        }
        _ if block.is_wart() => {
            let ripe = block.ripeness().unwrap_or(0.0);
            let height = 4 + (ripe * 7.0) as i32 - (random(x / 3, 0, 54) * 3.0) as i32;
            let up = 15 - y;
            let is_cap = up > height - 3;
            let is_there = up < height && (x % 5 < 4 && is_cap || x % 5 == 1 || x % 5 == 2);
            let color = if is_cap { [158, 40, 44] } else { [104, 28, 38] };
            let [r, g, b] = rough(color, x, y, 0.3);
            [r, g, b, if is_there { 255 } else { 0 }]
        }
        _ if block.is_stem() => {
            let ripe = block.ripeness().unwrap_or(0.0);
            let up = 15 - y;
            let sway = ((up as f32 * 0.7).sin() * 1.5) as i32;
            let is_stem = (x - 7 - sway).abs() < 1 && up < 4 + (ripe * 10.0) as i32;
            let is_leaf = is_stem || up % 4 == 1 && (x - 7).abs() < 4 && up < (ripe * 12.0) as i32;
            let [r, g, b] = rough([112 + (ripe * 60.0) as u8, 156, 70], x, y, 0.2);
            [r, g, b, if is_leaf { 255 } else { 0 }]
        }
        _ if block.is_bush() => {
            let ripe = block.ripeness().unwrap_or(0.0);
            let (up, from_center) = (15 - y, (x * 2 - 15).abs());
            let (wide, high) = (5.0 + ripe * 11.0, 5.0 + ripe * 9.0);
            let round = (from_center as f32 / wide).powi(2) + (up as f32 / high).powi(2);
            let is_leaf = round < 1.0 && random(x, y, 71) > round * 0.55;
            // Two pixels wide each.
            let is_berry = is_leaf && round < 0.8 && random(x / 2, y / 2, 72) < 0.24;
            let color = match block.berries() {
                Some(1) if is_berry => [206, 122, 106],
                Some(_) if is_berry => [190, 54, 58],
                _ => [76, 116, 66],
            };
            let [r, g, b] = rough(color, x, y, 0.22);
            [r, g, b, if is_leaf { 255 } else { 0 }]
        }
        _ if block.is_crop() => {
            let ripe = block.ripeness().unwrap_or(0.0);
            let is_carrot = block.stages() == 4;
            let height = (2.0 + ripe * if is_carrot { 7.0 } else { 12.0 }) as i32;
            let stem = height - (random(x, 0, 21) * 3.0) as i32;
            let up = 15 - y;
            // Stalks, some of them touching.
            let is_stalk = (x + (up + x / 3 * 5) / 6) % 3 != 1;
            let is_there = up < stem && (is_stalk || random(x, y, 22) < 0.3 * ripe);
            let green = [96, 142, 66];
            let color = match is_carrot {
                // The top of the carrot shows when it is ripe.
                true if ripe == 1.0 && up < 2 && x % 5 < 2 => [232, 142, 58],
                true => green,
                false => {
                    let mix = |i: usize| {
                        let gold = [214, 182, 92][i] as f32;
                        (green[i] as f32 + (gold - green[i] as f32) * ripe * ripe) as u8
                    };
                    let ear = if ripe > 0.8 && up > height - 5 {
                        1.12
                    } else {
                        0.95
                    };
                    shade([mix(0), mix(1), mix(2)], ear)
                }
            };
            let [r, g, b] = rough(color, x, y, 0.2);
            [r, g, b, if is_there { 255 } else { 0 }]
        }
        Cobweb => {
            let (dx, dy) = (2 * x - 15, 2 * y - 15);
            let (wide, high) = (dx.abs(), dy.abs());
            // Threads from the middle, and rings that hang between them.
            let is_ray = wide == high || wide == 1 || high == 1;
            let ring = wide.max(high) + wide.min(high) / 2;
            let is_ring = matches!(ring, 7 | 8 | 13 | 14 | 19 | 20) && random(x, y, 61) > 0.15;
            let [r, g, b] = rough([226, 228, 230], x, y, 0.08);
            [r, g, b, (is_ray || is_ring) as u8 * 255]
        }
        TallGrass => blades(shade(GREEN, 1.05), x, y, 13),
        DryGrass => blades(SAVANNA_GREEN, x, y, 14),
        Fern => blades([82, 128, 74], x, y, 11),
        RedFlower => flower([200, 82, 72], x, y),
        YellowFlower => flower([232, 206, 100], x, y),
        BlueFlower => flower([116, 138, 208], x, y),
        RedMushroom => mushroom([188, 74, 64], x, y),
        OakSapling => sapling([96, 134, 72], 11, x, y),
        JungleSapling => sapling([76, 128, 62], 13, x, y),
        SequoiaSapling => sapling([72, 106, 78], 7, x, y),
        AcaciaSapling => sapling([126, 140, 78], 15, x, y),
        BrownMushroom => mushroom([150, 112, 80], x, y),
        Planks => {
            // Four boards, each with an end somewhere.
            let end = [3, 11, 6, 14][y as usize / 4];
            let is_gap = y % 4 == 3 || x == end;
            let wood = shade([176, 142, 98], if is_gap { 0.87 } else { 1.0 });
            opaque(rough(wood, x, y / 4 * 4, 0.12))
        }
        MossyCobblestone => {
            let [r, g, b, a] = paint_block(Cobblestone, side, x, y);
            // Green spreads over the stones, in patches.
            if soft(x, y, 71) * 0.75 + random(x, y, 72) * 0.25 < 0.5 {
                return [r, g, b, a];
            }
            let [r, g, b] = shade([104, 132, 78], g as f32 / 140.0);
            [r, g, b, 255]
        }
        Cobblestone => {
            // Round stones, each with its own light, and dark lines between.
            let stones = [
                (2, 2),
                (8, 1),
                (13, 4),
                (4, 7),
                (10, 8),
                (0, 12),
                (6, 13),
                (13, 13),
            ];
            let distances = stones.map(|(stone_x, stone_y)| {
                // The image repeats: the closest way can be through the border.
                let away = |a: i32, b: i32| ((a - b + 24) % 16 - 8).pow(2);
                away(x, stone_x) + away(y, stone_y)
            });
            let mut closest = [0, 1, 2, 3, 4, 5, 6, 7];
            closest.sort_by_key(|stone| distances[*stone]);
            let edge = distances[closest[1]] - distances[closest[0]] < 6;
            let light = 0.9 + 0.16 * random(closest[0] as i32, 0, 14);
            let light = if edge { 0.78 } else { light };
            opaque(rough(shade(STONE, light), x, y, 0.12))
        }
        CraftingTable => {
            let wood = rough([176, 142, 98], x, y / 4, 0.12);
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let is_line = match side {
                Side::Top => x == 5 || x == 10 || y == 5 || y == 10,
                Side::Around => y == 4 || y > 4 && (x == 7 || x == 8),
                Side::Bottom => false,
            };
            opaque(shade(wood, if is_border || is_line { 0.72 } else { 1.0 }))
        }
        Chest => {
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let is_lid = side == Side::Around && y == 5;
            let is_lock = side == Side::Around && (7..9).contains(&x) && (4..8).contains(&y);
            let wood = rough([168, 124, 70], x, y / 4, 0.14);
            match (is_lock, is_border || is_lid) {
                (true, _) => [206, 206, 204, 255],
                (_, true) => opaque(shade(wood, 0.6)),
                _ => opaque(wood),
            }
        }
        ShulkerBox => {
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let is_lid = side == Side::Around && (y == 8 || y == 9 && !(4..=11).contains(&x));
            let is_ring =
                side == Side::Top && matches!((x * 2 - 15).abs().max((y * 2 - 15).abs()), 5 | 7);
            let light = match (is_lid, is_border || is_ring) {
                (true, _) => 0.62,
                (_, true) => 0.82,
                _ => 1.0,
            };
            opaque(rough(shade([154, 110, 156], light), x, y, 0.14))
        }
        Jukebox => {
            let is_edge = x == 0 || x == 15 || y == 0 || y == 15;
            let is_slot = side == Side::Top && (3..13).contains(&x) && matches!(y, 7 | 8);
            opaque(match () {
                _ if is_slot => [38, 28, 26],
                _ if is_edge => rough([104, 72, 50], x, y, 0.14),
                _ if side == Side::Top => rough([132, 92, 64], x, y / 4, 0.12),
                _ => rough([122, 80, 58], x / 4, y, 0.16),
            })
        }
        NoteBlock => {
            let is_edge = x == 0 || x == 15 || y == 0 || y == 15;
            // A quaver.
            let is_head = matches!(x, 5..=7) && matches!(y, 10..=11);
            let is_note =
                is_head || x == 8 && (4..=11).contains(&y) || y - x == -5 && x < 12 && x > 8;
            opaque(match () {
                _ if is_edge => rough([104, 72, 50], x, y, 0.14),
                _ if is_note => [70, 46, 34],
                _ => rough([140, 98, 68], x / 4, y, 0.12),
            })
        }
        Dispenser | DispenserUp | DispenserDown | Dropper | DropperUp | DropperDown => {
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let stone = rough(shade(STONE, if is_border { 0.8 } else { 0.95 }), x, y, 0.12);
            let front = match block {
                DispenserUp | DropperUp => Side::Top,
                DispenserDown | DropperDown => Side::Bottom,
                _ => Side::Around,
            };
            let (across, down) = ((x * 2 - 15).abs(), (y * 2 - 15).abs());
            // Round for one, a wide slot for the other.
            let far = match block.base() {
                Dispenser => ((across * across + down * down) as f32).sqrt() as i32,
                _ => (across - 2).max(down + 2),
            };
            opaque(match far {
                _ if side != front => stone,
                ..=5 => [44, 42, 46],
                6..=8 => rough(shade(STONE, 0.68), x, y, 0.1),
                _ => stone,
            })
        }
        Barrel | BarrelUp | BarrelDown => {
            let front = match block {
                BarrelUp => Side::Top,
                BarrelDown => Side::Bottom,
                _ => Side::Around,
            };
            let is_edge = x == 0 || x == 15 || y == 0 || y == 15;
            let far = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let wood = rough([150, 112, 70], x / 4, y, 0.16);
            opaque(match side == front {
                true if far < 14 => [58, 42, 30],
                true if is_edge => shade(wood, 0.66),
                true => wood,
                // Staves, held by two rings of iron.
                false if matches!(y, 3 | 12) => rough([112, 112, 116], x, y, 0.12),
                false if x % 4 == 3 => shade(wood, 0.72),
                false => wood,
            })
        }
        BeeNest | FullBeeNest | Beehive | FullBeehive => {
            let is_nest = matches!(block, BeeNest | FullBeeNest);
            let is_full = matches!(block, FullBeeNest | FullBeehive);
            let is_front = side == Side::Around;
            let is_door = is_front && (5..11).contains(&x) && (8..11).contains(&y);
            // Honey runs out of it.
            let runs = [0, 3, 1, 4, 2, 0][(x - 5).clamp(0, 5) as usize];
            let is_honey =
                is_front && is_full && (5..11).contains(&x) && (10..11 + runs).contains(&y);
            let honey: Color = [238, 172, 62];
            let color = match () {
                _ if is_honey => honey,
                _ if is_door && is_full => shade(honey, 0.8),
                _ if is_door => [74, 52, 40],
                // Straw, in rolls.
                _ if is_nest && y % 4 == 3 => [168, 126, 66],
                _ if is_nest => [212, 172, 98],
                _ if y % 5 == 4 || matches!(x, 0 | 15) => [142, 106, 66],
                _ => [188, 150, 94],
            };
            opaque(rough(color, if is_nest { x } else { x / 3 }, y, 0.12))
        }
        HoneyBlock => {
            let is_edge = matches!(x, 0 | 15) || matches!(y, 0 | 15);
            let is_core = (4..12).contains(&x) && (4..12).contains(&y);
            let light = match (is_edge, is_core) {
                (true, _) => 0.9,
                (_, true) => 0.95,
                _ => 1.05,
            };
            opaque(rough(shade([240, 176, 72], light), x, y, 0.05))
        }
        Smoker | LitSmoker | BlastFurnace | LitBlastFurnace => {
            let is_lit = matches!(block, LitSmoker | LitBlastFurnace);
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let is_smoker = matches!(block, Smoker | LitSmoker);
            let is_mouth = (3..13).contains(&x)
                && match is_smoker {
                    true => (9..13).contains(&y),
                    false => (6..12).contains(&y),
                };
            let is_grate = is_mouth && !is_smoker && x % 3 == 0;
            let body = match (is_smoker, side) {
                // Logs around the stone.
                (true, _) if !(2..14).contains(&x) => rough([112, 88, 62], x, y / 4, 0.18),
                (true, _) => rough(shade(STONE, 0.86), x, y, 0.14),
                (false, Side::Around) if !(4..=13).contains(&y) => {
                    rough([124, 126, 132], x, y, 0.1)
                }
                (false, _) => rough([96, 98, 104], x, y, 0.1),
            };
            let is_fire = is_lit && random(x, y, 63) > 0.3;
            opaque(match side {
                Side::Around if is_grate => [120, 122, 128],
                Side::Around if is_mouth && is_fire => [244, 170, 76],
                Side::Around if is_mouth => [48, 46, 50],
                _ if is_border => shade(body, 0.82),
                _ => body,
            })
        }
        Furnace | LitFurnace => {
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let stone = rough(shade(STONE, if is_border { 0.8 } else { 0.95 }), x, y, 0.12);
            let is_mouth =
                (3..13).contains(&x) && (8..14).contains(&y) && !(y == 8 && (x == 3 || x == 12));
            let is_slit = (4..12).contains(&x) && (y == 3 || y == 5);
            // Flames of different heights.
            let is_fire = block == LitFurnace && y > 9 + (random(x / 2, 0, 15) * 3.0) as i32;
            opaque(match side {
                Side::Around if is_mouth && is_fire && y > 12 => [250, 214, 120],
                Side::Around if is_mouth && is_fire => [236, 150, 60],
                Side::Around if is_mouth || is_slit => [52, 50, 52],
                _ => stone,
            })
        }
        _ if block.is_wool() => {
            // Curls: soft bumps, lighter above than below.
            let bump = soft(x, y, 17) - soft(x, (y + 1) % 16, 17);
            opaque(rough(shade(color, 0.97 + bump * 0.3), x, y, 0.12))
        }
        // In hand, then the lower and the upper half.
        Door | IronDoor => {
            let [red, green, blue] = match block {
                Door => [168, 130, 84],
                _ => [206, 206, 208],
            };
            let wood = rough([red, green, blue], x / 4, y, 0.14);
            let (x, y) = match side {
                Side::Around if !(4..12).contains(&x) => return [red, green, blue, 0],
                Side::Around => ((x - 4) * 2, y * 2 % 16),
                _ => (x, y),
            };
            let is_upper = side == Side::Bottom;
            let is_border = !(2..14).contains(&x) || (if is_upper { y < 2 } else { y > 13 });
            let is_window =
                is_upper && (4..12).contains(&x) && (4..10).contains(&y) && x != 7 && x != 8;
            let is_groove = !is_upper && (x == 4 || x == 11) && y > 2 && y < 12;
            let is_handle = !is_upper && (11..13).contains(&x) && y < 2;
            match (is_window, is_handle) {
                (true, _) => [176, 206, 214, 255],
                (_, true) => [84, 84, 86, 255],
                _ => opaque(shade(wood, if is_border || is_groove { 0.78 } else { 1.0 })),
            }
        }
        // In hand, then the blanket and the wood.
        _ if block.is_bed() => match (side, x, y) {
            (Side::Top, ..) => opaque(rough(color, x, y, 0.1)),
            (Side::Bottom, ..) => opaque(rough([176, 142, 98], x, y / 4, 0.12)),
            (_, 1..=4, 6..=7) => [236, 236, 232, 255],
            (_, 1..=14, 8..=10) => opaque(color),
            (_, 1..=14, 11) | (_, 1 | 2 | 13 | 14, 12..=13) => [150, 116, 76, 255],
            _ => [color[0], color[1], color[2], 0],
        },
        Torch => match (x, y) {
            (7 | 8, 5) => [255, 240, 176, 255],
            (7 | 8, 6) => [248, 190, 92, 255],
            (7, 7..) => [150, 116, 76, 255],
            (8, 7..) => [124, 94, 62, 255],
            _ => [150, 116, 76, 0],
        },
        Glass => {
            let is_border = x == 0 || x == 15 || y == 0 || y == 15;
            let is_shine =
                (x + y == 8 || x + y == 9) && (2..7).contains(&x) || x + y == 21 && x > 9 && x < 13;
            [206, 228, 232, if is_border || is_shine { 255 } else { 0 }]
        }
        _ if block.is_item() => paint_item(block, x, y),
        _ => {
            // DeadBush.
            // Branches going up and outward from the root.
            let (from_center, height) = ((x * 2 - 15).abs(), 15 - y);
            let branch = (from_center - height).abs() < 2
                || from_center < 2 && height < 9
                || (from_center - height * 2).abs() < 2 && height < 7;
            [122, 86, 46, if branch { 255 } else { 0 }]
        }
    }
}

/// The pixels of a flat block or item that aren't empty.
pub fn item_pixels(block: Block) -> impl Iterator<Item = (i32, i32)> {
    let size = SIZE as i32;
    (0..size * size)
        .map(move |i| (i % size, i / size))
        .filter(move |(x, y)| paint_block(block, Side::Around, *x, *y)[3] > 0)
}

/// Sticks and tools go from the bottom left to the top right.
fn paint_item(block: Block, x: i32, y: i32) -> [u8; 4] {
    // From 0 to 30 along the handle, and how far from it, up being negative.
    let (along, aside) = (x + 15 - y, x - (15 - y));
    let is_handle = aside.abs() < 2 && (3..25).contains(&along);
    if let Some((material, place)) = block.armor() {
        return armor(material, place, x, y);
    }
    match block {
        Block::Coal => return lump([58, 58, 64], x, y),
        Block::Charcoal => return lump([76, 66, 58], x, y),
        Block::IronIngot => return ingot([212, 210, 208], x, y),
        Block::GoldIngot => return ingot([236, 204, 96], x, y),
        Block::Shears => return shears(x, y),
        Block::RawFish => return fish([136, 164, 182], x, y),
        Block::CookedFish => return fish([186, 146, 98], x, y),
        Block::RawMutton => return steak([206, 96, 88], [238, 214, 200], x, y),
        Block::CookedMutton => return steak([150, 98, 62], [196, 156, 112], x, y),
        Block::RawBeef => return steak([190, 62, 58], [240, 206, 196], x, y),
        Block::CookedBeef => return steak([122, 76, 50], [168, 118, 80], x, y),
        Block::RawPork => return steak([238, 156, 150], [250, 216, 206], x, y),
        Block::CookedPork => return steak([202, 146, 92], [230, 188, 132], x, y),
        Block::RawChicken => return leg([240, 200, 180], x, y),
        Block::CookedChicken => return leg([196, 128, 70], x, y),
        Block::RottenFlesh => return steak([136, 104, 66], [112, 128, 72], x, y),
        Block::Apple | Block::GoldenApple => {
            let skin = if block == Block::Apple {
                [200, 58, 50]
            } else {
                [240, 196, 72]
            };
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 19).pow(2);
            let light = 1.2 - (x + y - 8) as f32 * 0.03;
            return match (x, y) {
                (8, 1..=5) => [110, 80, 52, 255],
                (9..=11, 2 | 3) => [98, 150, 72, 255],
                _ if distance < 100 => opaque(rough(shade(skin, light), x, y, 0.15)),
                _ => [0; 4],
            };
        }
        Block::Egg => {
            // Narrower at the top.
            let wide = if y < 9 { 2 } else { 1 };
            let distance = ((x * 2 - 15) * wide).pow(2) / wide + (y * 2 - 18).pow(2);
            let light = 1.08 - (x + y - 8) as f32 * 0.02;
            let color = rough(shade([228, 214, 186], light), x, y, 0.06);
            return if distance < 90 { opaque(color) } else { [0; 4] };
        }
        Block::Snowball => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let light = 1.04 - (x + y - 8) as f32 * 0.015;
            let color = rough(shade([232, 238, 246], light), x, y, 0.05);
            return if distance < 110 {
                opaque(color)
            } else {
                [0; 4]
            };
        }
        _ if matches!(block, Block::GlassBottle | Block::HoneyBottle) || block.is_bottled() => {
            return bottle(block, x, y);
        }
        Block::Sugar => return heap([242, 242, 246], x, y),
        Block::NetherWart => {
            let spots = [(5, 6), (10, 5), (7, 10), (11, 10), (4, 12)];
            let is_there = spots
                .iter()
                .any(|(a, b)| (x - a).pow(2) + (y - b).pow(2) < 6);
            let color = rough([156, 38, 44], x, y, 0.35);
            return if is_there { opaque(color) } else { [0; 4] };
        }
        Block::MelonSeeds | Block::PumpkinSeeds => {
            let spots = [(4, 6), (8, 4), (11, 8), (6, 10), (9, 12), (12, 12)];
            let is_seed = spots.iter().any(|(a, b)| (x - a).abs() + (y - b).abs() < 2);
            let color = match block {
                Block::MelonSeeds => [58, 46, 38],
                _ => [226, 214, 170],
            };
            return if is_seed { opaque(color) } else { [0; 4] };
        }
        Block::MelonSlice | Block::GlisteringMelon => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 6).pow(2);
            let is_gold = block == Block::GlisteringMelon;
            let color = match distance {
                _ if y < 4 => return [0; 4],
                0..110 if (x * 3 + y * 5) % 11 == 0 => [58, 34, 34],
                0..110 if is_gold && (x + y * 3) % 5 < 2 => [246, 214, 104],
                0..110 => [216, 76, 66],
                110..145 => [206, 214, 158],
                145..200 if is_gold => [236, 196, 84],
                145..200 => [96, 140, 56],
                _ => return [0; 4],
            };
            return opaque(rough(color, x, y, 0.14));
        }
        Block::GoldenCarrot => {
            let [r, g, b, a] = paint_item(Block::Carrot, x, y);
            let light = (r as f32 + g as f32 + b as f32) / 480.0;
            let [r, g, b] = shade([246, 208, 92], light.min(1.05));
            return [r, g, b, a];
        }
        Block::SpiderEye | Block::FermentedSpiderEye => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let is_fresh = block == Block::SpiderEye;
            let color = match distance {
                0..20 => [38, 12, 18],
                20..60 if is_fresh => [214, 62, 66],
                20..60 => [176, 118, 92],
                60..130 if is_fresh => [140, 30, 44],
                60..130 => [124, 74, 74],
                _ => return [0; 4],
            };
            return opaque(rough(color, x, y, 0.2));
        }
        Block::MagmaCream => {
            let [r, g, b, a] = paint_item(Block::SlimeBall, x, y);
            if a == 0 {
                return [0; 4];
            }
            let is_hot = soft(x, y, 55) > 0.55;
            let color = if is_hot {
                [244, 158, 58]
            } else {
                [150, 96, 50]
            };
            return opaque(shade(color, (r as f32 + g as f32 + b as f32) / 440.0));
        }
        Block::EndCrystal => {
            let distance = (x * 2 - 15).abs().max((y * 2 - 13).abs());
            let is_base = y > 12 && (4..12).contains(&x);
            return match distance {
                _ if is_base => opaque(rough([98, 98, 104], x, y, 0.2)),
                0..5 => opaque([214, 132, 204]),
                9 | 10 => [206, 226, 236, 255],
                _ => [0; 4],
            };
        }
        Block::ShulkerShell => {
            let from_center = (x * 2 - 15).abs();
            let is_shell = (4..12).contains(&y) && from_center < 5 + (y - 3) * 2;
            let is_hollow = y > 9 && from_center < 9;
            let light = if is_hollow {
                0.6
            } else {
                1.12 - y as f32 * 0.03
            };
            let color = rough(shade([158, 114, 160], light), x, y, 0.12);
            return if is_shell { opaque(color) } else { [0; 4] };
        }
        // On its side, with the string at the end.
        Block::NameTag => {
            let is_tag = aside.abs() < 6 && (4..19).contains(&along) && along + aside.abs() < 21;
            let is_line = matches!(along, 8 | 11) && aside.abs() < 4;
            let is_string = aside.abs() < 1 && (19..28).contains(&along);
            return match (is_tag, is_line || along > 15 && aside == 0) {
                (true, true) => opaque(rough([128, 104, 78], x, y, 0.1)),
                (true, _) => opaque(rough([222, 206, 170], x, y, 0.1)),
                _ if is_string => opaque([170, 150, 120]),
                _ => [0; 4],
            };
        }
        _ if let Some((metal, _)) = block.horse_armor() => {
            let color = [[204, 206, 212], [240, 206, 98], [132, 210, 208]][metal];
            let is_head = (10..15).contains(&x) && (2..6).contains(&y) || (x, y) == (11, 1);
            let is_neck = (9..12).contains(&x) && (5..9).contains(&y);
            let is_body = (2..12).contains(&x) && (8..13).contains(&y);
            let is_gap = (5..8).contains(&x) && y > 9;
            let is_eye = (x, y) == (12, 3);
            return match (is_head || is_neck || is_body) && !is_gap && !is_eye {
                true if y == 12 || x == 14 => opaque(rough(shade(color, 0.76), x, y, 0.06)),
                true => opaque(rough(color, x, y, 0.08)),
                false => [0; 4],
            };
        }
        Block::Saddle => {
            let bend = (x - 7).pow(2) / 14;
            let is_seat = (3..13).contains(&x) && (4 - bend / 2 + 2..8).contains(&y);
            let is_flap = (4..12).contains(&x) && (8..12).contains(&y);
            let is_strap = matches!(x, 6 | 9) && (12..14).contains(&y);
            let is_iron = (5..11).contains(&x) && y == 14 && x != 7 && x != 8;
            return match (is_seat, is_flap || is_strap, is_iron) {
                (true, ..) => opaque(rough([150, 92, 54], x, y, 0.15)),
                (_, true, _) => opaque(rough([118, 70, 42], x, y, 0.15)),
                (.., true) => opaque(rough([176, 178, 184], x, y, 0.1)),
                _ => [0; 4],
            };
        }
        Block::Shield => {
            let half = if y < 10 { 6 } else { 6 - (y - 9) };
            let far = (2 * x - 15).abs() / 2;
            let is_boss = far < 2 && (5..9).contains(&y);
            return match far {
                _ if !(1..15).contains(&y) || far > half => [0; 4],
                _ if far == half || y == 1 || is_boss => opaque(rough([176, 178, 184], x, y, 0.1)),
                _ => opaque(rough([148, 108, 66], x / 3, y, 0.2)),
            };
        }
        Block::FishingRod => {
            let is_stick = aside.abs() < 2 && (2..28).contains(&along);
            // Hangs from the tip.
            let is_line = x == 14 && (3..12).contains(&y);
            let is_hook = (12..14).contains(&y) && (13..15).contains(&x);
            return match (is_stick, is_line, is_hook) {
                (true, ..) => opaque(rough([138, 100, 62], x, y, 0.2)),
                (_, true, _) => [214, 214, 214, 255],
                (.., true) => [186, 60, 54, 255],
                _ => [0; 4],
            };
        }
        dye if (Block::OrangeDye as u16..=Block::InkSac as u16).contains(&(dye as u16)) => {
            let color = dye.dyes().map_or([0; 3], |color| COLORS[color].light);
            return heap(color, x, y);
        }
        Block::ChestMinecart if (2..6).contains(&y) && (3..13).contains(&x) => {
            let is_lock = (7..9).contains(&x) && y > 3;
            let light = if x == 3 || x == 12 || y == 2 {
                0.75
            } else {
                1.0
            };
            return opaque(match is_lock {
                true => [196, 196, 200],
                false => rough(shade([170, 122, 62], light), x, y, 0.12),
            });
        }
        Block::Minecart | Block::ChestMinecart => {
            let away = (x * 2 - 15).abs();
            let is_body = (5..12).contains(&y) && away <= 14 - (y - 5) / 2;
            let is_wheel = (12..14).contains(&y) && (5..10).contains(&away);
            let light = match y {
                5 => 0.6,
                _ if away > 11 => 0.8,
                _ => 1.0,
            };
            return match (is_body, is_wheel) {
                (true, _) => opaque(rough(shade([142, 144, 150], light), x, y, 0.12)),
                (_, true) => opaque([70, 70, 74]),
                _ => [0; 4],
            };
        }
        Block::Compass | Block::Clock => return paint_dial(block, 0.0, x, y),
        _ if let Some(disc) = block.disc() => {
            let away = glam::Vec2::new(x as f32 - 7.5, (y as f32 - 7.5) * 1.25).length();
            let label = [
                [132, 184, 104],
                [226, 160, 176],
                [232, 190, 96],
                [112, 128, 204],
            ][disc];
            return match away {
                7.6.. => [0; 4],
                ..0.8 => [40, 40, 46, 255],
                ..2.9 => opaque(rough(label, x, y, 0.1)),
                // The light on the grooves.
                _ if (x - 7) * (y - 7) > 3 && away > 4.0 => opaque([84, 84, 94]),
                _ => opaque(rough([54, 54, 62], x, y, 0.12)),
            };
        }
        Block::Lead => {
            // A loop, then the rest of the rope.
            let away = glam::Vec2::new(x as f32 - 9.5, y as f32 - 5.5).length();
            let is_loop = (2.6..4.4).contains(&away);
            let is_rope = x < 8 && (x + y - 15).abs() < 2 && y > 7;
            return match is_loop || is_rope {
                true => opaque(rough([150, 108, 70], x + y, y, 0.2)),
                false => [0; 4],
            };
        }
        Block::Map => {
            let edge = x.min(15 - x).min(y.min(15 - y));
            let land = soft(x + 3, y, 71) + soft(x, y + 5, 72);
            return match (edge, land) {
                (0, _) => [0; 4],
                (1, _) => opaque(rough([204, 186, 142], x, y, 0.12)),
                (_, 1.05..) => opaque(rough([122, 156, 96], x, y, 0.1)),
                (_, ..0.8) => opaque(rough([104, 146, 190], x, y, 0.1)),
                _ => opaque(rough([224, 208, 166], x, y, 0.1)),
            };
        }
        Block::ItemFrame => {
            let edge = x.min(15 - x).min(y.min(15 - y));
            return match edge {
                0 => [0; 4],
                1 | 2 => opaque(rough([176, 136, 84], x, y, 0.14)),
                _ => opaque(rough([128, 80, 52], x, y, 0.14)),
            };
        }
        Block::ArmorStand => {
            let away = (x * 2 - 15).abs();
            let is_foot = y > 12 && away < 12;
            let is_wood = match y {
                0..4 => away < 4,
                4 | 5 => away < 12,
                6..10 => (3..6).contains(&away) || away > 8 && away < 12,
                10 => away < 6,
                _ => (3..6).contains(&away),
            };
            return match (is_foot, is_wood) {
                (true, _) => opaque(rough([134, 134, 138], x, y, 0.12)),
                (_, true) => opaque(rough([176, 136, 84], x, y, 0.14)),
                _ => [0; 4],
            };
        }
        Block::Boat => {
            let away = (x * 2 - 15).abs();
            let is_hull = (7..13).contains(&y) && away <= 15 - (y - 8).max(0) * 2;
            let is_inside = y == 7 && away < 12;
            let light = match (is_inside, y % 2) {
                (true, _) => 0.55,
                (_, 0) => 0.86,
                _ => 1.0,
            };
            let color = rough(shade([176, 136, 84], light), x, y, 0.12);
            return if is_hull { opaque(color) } else { [0; 4] };
        }
        Block::Elytra => {
            let away = (x * 2 - 15).abs() / 2;
            // Two wings that part toward the bottom.
            let is_wing = (2..14).contains(&y) && away <= 2 + y / 3 && away >= (y - 4) / 3;
            let light = if (away + y) % 4 == 0 { 0.84 } else { 1.0 };
            let color = rough(shade([164, 156, 178], light), x, y, 0.12);
            return if is_wing { opaque(color) } else { [0; 4] };
        }
        Block::FireworkRocket => {
            let is_body = (6..10).contains(&x) && (4..12).contains(&y);
            let is_tip = (1..4).contains(&y) && (x * 2 - 15).abs() < y * 2;
            let color = match (is_body, is_tip) {
                (true, _) if (x + y) % 4 < 2 => [226, 222, 214],
                (true, _) | (_, true) => [206, 86, 80],
                _ if x == 8 && y >= 12 => [138, 104, 70],
                _ => return [0; 4],
            };
            return opaque(rough(color, x, y, 0.1));
        }
        Block::GhastTear => {
            let wide = if y < 9 { (y - 2) / 2 } else { 13 - y };
            let is_tear = (3..14).contains(&y) && (x * 2 - 15).abs() <= wide * 2 + 1;
            let color = rough([212, 226, 230], x, y, 0.14);
            return if is_tear { opaque(color) } else { [0; 4] };
        }
        Block::ChorusFruit | Block::PoppedChorusFruit => {
            let is_popped = block == Block::PoppedChorusFruit;
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let color = match (soft(x, y, 52) > 0.6, is_popped) {
                (true, true) => [226, 206, 226],
                (_, true) => [178, 138, 180],
                (true, _) => [158, 112, 164],
                _ => [112, 70, 122],
            };
            let most = if is_popped && (x + y) % 5 == 0 {
                90
            } else {
                130
            };
            return if distance < most {
                opaque(rough(color, x, y, 0.2))
            } else {
                [0; 4]
            };
        }
        Block::SlimeBall => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 16).pow(2);
            let light = 1.2 - (x + y) as f32 * 0.02;
            let is_shine = (x - 5).abs() + (y - 5).abs() < 2;
            let color = if is_shine {
                [206, 238, 196]
            } else {
                [122, 190, 106]
            };
            return if distance < 110 {
                opaque(rough(shade(color, light), x, y, 0.15))
            } else {
                [0; 4]
            };
        }
        Block::Emerald => {
            let (across, down) = ((x * 2 - 15).abs(), (y * 2 - 15).abs());
            if across > 8 || down > 13 || across + down > 17 {
                return [0; 4];
            }
            let light = match (x < 7, across < 4 && down < 9) {
                (_, true) => 1.0,
                (true, _) => 1.2,
                _ => 0.76,
            };
            return opaque(rough(shade([64, 200, 110], light), x, y, 0.12));
        }
        Block::Lapis => return lump([52, 84, 196], x, y),
        Block::NetherStar => {
            let far = |place: i32| (place as f32 - 7.5).abs();
            let size = far(x).sqrt() + far(y).sqrt();
            let glow = (3.1 - size).clamp(0.0, 1.0);
            return match size < 3.1 {
                true => opaque(shade([196, 214, 216], 0.92 + glow * 0.3)),
                false => [0; 4],
            };
        }
        Block::Quartz => return lump([230, 220, 212], x, y),
        Block::Paper => {
            let is_sheet = (3..13).contains(&x) && (2..14).contains(&y) && x + y > 6;
            let is_line = y % 3 == 1 && (5..11).contains(&x) && y > 4;
            let color = if is_line {
                [204, 204, 200]
            } else {
                [240, 238, 230]
            };
            return if is_sheet {
                opaque(rough(color, x, y, 0.05))
            } else {
                [0; 4]
            };
        }
        Block::Book | Block::EnchantedBook => {
            let is_enchanted = block == Block::EnchantedBook;
            if !(3..13).contains(&x) || !(2..15).contains(&y) {
                return [0; 4];
            }
            let color = match (x, y) {
                (_, 12 | 13) if x > 3 => [236, 230, 212],
                (3 | 4, _) if is_enchanted => [84, 48, 104],
                (3 | 4, _) => [98, 58, 36],
                // A golden sign on it.
                (7..=10, 5..=8) if is_enchanted && (x + y) % 2 == 1 => [226, 196, 104],
                _ if is_enchanted => [134, 78, 150],
                _ => [138, 84, 52],
            };
            return opaque(rough(color, x, y, 0.12));
        }
        Block::GlowstoneDust => return heap([240, 200, 116], x, y),
        Block::BlazePowder => return heap([242, 168, 58], x, y),
        Block::ClayBall => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 16).pow(2);
            let light = 1.1 - (x + y) as f32 * 0.012;
            let color = rough(shade([164, 170, 182], light), x, y, 0.1);
            return if distance < 110 {
                opaque(color)
            } else {
                [0; 4]
            };
        }
        Block::Brick => {
            // Seen from a corner: its top is lighter.
            let row = y + (x - 8) / 3;
            let is_there = (2..14).contains(&x) && (5..12).contains(&row);
            let light = if row < 8 { 1.12 } else { 0.9 };
            let color = rough(shade([164, 92, 76], light), x, y, 0.12);
            return if is_there { opaque(color) } else { [0; 4] };
        }
        Block::GoldNugget | Block::IronNugget => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 17).pow(2) * 2;
            let metal = match block {
                Block::GoldNugget => [240, 206, 98],
                _ => [214, 214, 218],
            };
            let color = rough(metal, x, y, 0.3);
            return if distance < 46 { opaque(color) } else { [0; 4] };
        }
        Block::BlazeRod => {
            let light = if aside < 0 { 1.1 } else { 0.86 };
            let color = rough(shade([238, 176, 60], light), x, y, 0.2);
            let is_rod = aside.abs() < 3 && (4..27).contains(&along);
            return if is_rod { opaque(color) } else { [0; 4] };
        }
        Block::EyeOfEnder => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let pupil = (x * 2 - 15).abs() < 4 && (y * 2 - 15).abs() < 10;
            let color = match distance {
                _ if pupil => [24, 40, 34],
                0..60 => [140, 206, 116],
                _ => [58, 132, 104],
            };
            return if distance < 130 {
                opaque(rough(color, x, y, 0.2))
            } else {
                [0; 4]
            };
        }
        Block::Bucket => return bucket(None, x, y),
        Block::WaterBucket => return bucket(Some([64, 118, 196]), x, y),
        Block::MilkBucket => return bucket(Some([246, 246, 242]), x, y),
        Block::LavaBucket => return bucket(Some([238, 140, 52]), x, y),
        Block::FlintAndSteel => {
            let ring = (x - 5).pow(2) + (y - 5).pow(2);
            let is_steel = (9..22).contains(&ring) && !(x > 6 && y > 5);
            let is_flint = (x - 11).abs() + (y - 11).abs() < 4;
            return match (is_steel, is_flint) {
                (true, _) => opaque(rough([206, 206, 204], x, y, 0.12)),
                (_, true) => opaque(rough([78, 78, 86], x, y, 0.3)),
                _ => [0; 4],
            };
        }
        Block::Seeds => {
            let spots = [(4, 6), (8, 4), (11, 8), (6, 10), (9, 12), (12, 12), (3, 12)];
            let is_seed = spots.iter().any(|(a, b)| (x - a).abs() + (y - b).abs() < 2);
            let green = shade([120, 152, 74], 0.85 + 0.3 * random(x, y, 20));
            return if is_seed { opaque(green) } else { [0; 4] };
        }
        Block::Bread => return bread(x, y),
        Block::SweetBerries => {
            let is_in = |(a, b): &(i32, i32)| (x - a).pow(2) + (y - b).pow(2) < 7;
            let berries = [(4, 10), (10, 12), (11, 6)];
            let is_stem = matches!((x, y), (5, 7) | (6, 6) | (7, 5) | (8, 4) | (9, 4) | (7, 3));
            return match berries.iter().find(|berry| is_in(berry)) {
                Some((a, b)) if (x, y) == (a - 1, b - 1) => opaque([232, 150, 146]),
                Some(_) => opaque(rough([188, 52, 58], x, y, 0.16)),
                None if is_stem => opaque(rough([92, 124, 66], x, y, 0.12)),
                None => [0; 4],
            };
        }
        Block::Honeycomb => {
            // Cells, every other row half a cell further.
            let row = (y - 2).div_euclid(4);
            let (across, down) = ((x + row % 2 * 2) % 4, (y - 2).rem_euclid(4));
            let is_there = (x * 2 - 15).abs() + (y * 2 - 15).abs() / 2 < 17 && (2..14).contains(&y);
            let is_wall = across == 0 || down == 0 || across % 2 == 1 && down % 2 == 1;
            let color = if is_wall {
                [250, 206, 110]
            } else {
                [218, 146, 52]
            };
            let [r, g, b] = rough(color, x, y, 0.08);
            return [r, g, b, if is_there { 255 } else { 0 }];
        }
        Block::Cookie => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let chips = [(5, 5), (10, 4), (8, 8), (4, 10), (11, 10), (8, 12)];
            let is_chip = chips.iter().any(|(a, b)| (x - a).abs() + (y - b).abs() < 2);
            return match (distance, is_chip) {
                (0..150, true) => opaque(rough([92, 60, 42], x, y, 0.2)),
                (0..110, _) => opaque(rough([206, 154, 92], x, y, 0.14)),
                (0..150, _) => opaque(rough([176, 124, 70], x, y, 0.14)),
                _ => [0; 4],
            };
        }
        Block::CocoaBeans => {
            let beans = [(5, 5), (10, 8), (5, 11)];
            let bean = |(a, b): (i32, i32)| (x - a).pow(2) * 2 + (y - b).pow(2) * 3;
            let nearest = beans.map(bean).into_iter().min().unwrap_or(99);
            let is_shine = beans.iter().any(|(a, b)| (x + 1, y + 1) == (*a, *b));
            return match nearest {
                0..20 if is_shine => opaque([176, 124, 86]),
                0..20 => opaque(rough([128, 80, 50], x, y, 0.2)),
                _ => [0; 4],
            };
        }
        Block::Carrot => {
            let is_leaf = aside.abs() < 5 && along > 20 && (x + y * 2) % 3 != 0;
            let is_root = aside.abs() < (along + 1) / 4 && (3..21).contains(&along);
            return match (is_root, is_leaf) {
                (true, _) => opaque(rough([232, 142, 58], along / 3, 0, 0.2)),
                (_, true) => [98, 150, 72, 255],
                _ => [0; 4],
            };
        }
        Block::Wheat => {
            let is_ear = along > 15 && aside.abs() < 4 && (along + aside.abs()) % 3 != 0;
            return match (is_ear, is_handle) {
                (true, _) => opaque(rough([222, 190, 96], x, y, 0.2)),
                (_, true) => [190, 164, 86, 255],
                _ => [0; 4],
            };
        }
        Block::Bow => {
            // The string goes straight between the ends of the wood.
            let (far, up) = (x + y - 15, (x - y).abs());
            let bend = 8 - up.pow(2) / 22;
            let is_wood = (bend - 1..=bend + 1).contains(&-far) && up < 14;
            let is_string = far.abs() < 2 && up < 13 && !is_wood && far >= 0;
            return match (is_wood, is_string) {
                (true, _) => opaque(rough([138, 100, 62], x, y, 0.2)),
                (_, true) => [226, 226, 226, 255],
                _ => [0; 4],
            };
        }
        Block::Crossbow | Block::LoadedCrossbow => {
            let is_loaded = block == Block::LoadedCrossbow;
            let wide = aside.abs();
            let bend = 23 - wide.pow(2) / 22;
            let is_arm = (bend - 1..=bend + 1).contains(&along) && wide < 13;
            // Pulled back until it is shot.
            let string = if is_loaded { 9 + wide * 2 / 3 } else { 17 };
            let is_string = (string - along).abs() < 1 && wide < 12;
            return match () {
                _ if is_loaded && wide < 2 && along > 10 => [214, 214, 208, 255],
                _ if is_arm => opaque(rough([122, 124, 130], x, y, 0.15)),
                _ if wide < 2 && (3..25).contains(&along) => {
                    opaque(rough([132, 96, 60], x, y, 0.2))
                }
                _ if is_string => [226, 226, 226, 255],
                _ => [0; 4],
            };
        }
        Block::Trident => {
            let wide = aside.abs();
            let is_prong = matches!(wide, 0 | 1 | 5 | 6) && (21..28).contains(&along);
            let is_bar = wide < 7 && (19..22).contains(&along);
            return match () {
                _ if is_prong => opaque(rough([150, 206, 196], x, y, 0.12)),
                _ if is_bar || wide < 2 && (2..20).contains(&along) => {
                    opaque(rough([82, 142, 136], x, y, 0.16))
                }
                _ => [0; 4],
            };
        }
        Block::Arrow => {
            let is_point = along > 24 && aside.abs() < 29 - along;
            let is_feather = along < 8 && along > 1 && aside.abs() < 4 && aside.abs() > 1;
            return match (
                is_point,
                is_feather,
                aside.abs() < 2 && (3..26).contains(&along),
            ) {
                (true, ..) => opaque(rough([120, 122, 128], x, y, 0.15)),
                (_, true, _) => [232, 232, 228, 255],
                (.., true) => [132, 100, 66, 255],
                _ => [0; 4],
            };
        }
        Block::String => {
            let wave = ((x as f32) * 0.8).sin() * 2.5 + 13.0 - x as f32 * 0.8;
            let is_there = (y as f32 - wave).abs() < 1.0 && (1..15).contains(&x);
            return [232, 232, 232, if is_there { 255 } else { 0 }];
        }
        Block::Flint => return lump([82, 82, 90], x + (y - 8) / 3, y),
        Block::Bone => {
            let is_knob = [(5, 1), (5, 3), (25, 1), (25, 3)]
                .iter()
                .any(|(end, side)| {
                    let turn = if *side == 1 { -3 } else { 3 };
                    (along - end).abs() + (aside - turn).abs() < 4
                });
            let is_there = is_knob || aside.abs() < 2 && (4..27).contains(&along);
            let [r, g, b] = rough([226, 224, 208], x, y, 0.12);
            return [r, g, b, if is_there { 255 } else { 0 }];
        }
        Block::BoneMeal => return heap([232, 232, 226], x, y),
        Block::Gunpowder => return heap([104, 104, 108], x, y),
        Block::EnderPearl => {
            let distance = (x * 2 - 15).pow(2) + (y * 2 - 15).pow(2);
            let light = 1.3 - distance as f32 * 0.004 - (x + y) as f32 * 0.02;
            let color = rough(shade([44, 128, 112], light), x, y, 0.25);
            return if distance < 130 {
                opaque(color)
            } else {
                [0; 4]
            };
        }
        Block::Leather => return hide([164, 104, 66], x, y),
        Block::PhantomMembrane => return hide([206, 200, 178], x, y),
        Block::Feather => return feather(x, y),
        Block::Diamond => return gem([126, 208, 208], x, y),
        _ => {}
    }
    let (is_head, is_handle) = match block.tool() {
        None => (false, is_handle),
        Some((Tool::Pickaxe, _)) => {
            let (from_x, from_y) = (x - 3, 12 - y);
            let distance = from_x * from_x + from_y * from_y;
            let is_arc = (85..136).contains(&distance) && from_x > 0 && from_y > 0;
            (is_arc, is_handle)
        }
        Some((Tool::Axe, _)) => {
            // Wider toward its edge, on one side only.
            let blade = (-9..1).contains(&aside);
            (blade && (along - 20).abs() < 3 - aside / 3, is_handle)
        }
        Some((Tool::Shovel, _)) => {
            let distance = (x - 12).pow(2) + (y - 3).pow(2);
            (distance < 11, is_handle && along < 20)
        }
        Some((Tool::Hoe, _)) => {
            // A short blade, on one side of the end.
            let blade = (20..24).contains(&along) && (-9..2).contains(&aside);
            (blade, is_handle)
        }
        Some((Tool::Sword, _)) => {
            let blade = aside.abs() < 3 && (10..29).contains(&along);
            let guard = (8..11).contains(&along) && aside.abs() < 6;
            (blade || guard, is_handle && along < 9)
        }
    };
    let head = match block.tool() {
        Some((_, 1)) => [168, 130, 84],
        Some((_, 2)) => [146, 146, 150],
        Some((_, 3)) => [216, 208, 202],
        _ => [126, 208, 208],
    };
    // Lighter on the side of the sun.
    let light = if aside < 0 { 1.06 } else { 0.88 };
    match (is_head, is_handle) {
        (true, _) => opaque(rough(shade(head, light), x, y, 0.12)),
        (_, true) => opaque(rough(shade([132, 100, 66], light), x, y, 0.12)),
        _ => [132, 100, 66, 0],
    }
}

/// A small crown on a stem. `wide` is that of its bottom, twice.
fn sapling(green: Color, wide: i32, x: i32, y: i32) -> [u8; 4] {
    let from_center = (x * 2 - 15).abs();
    let is_crown = (2..11).contains(&y) && from_center <= wide * (y + 2) / 12;
    let is_there = is_crown && random(x, y, 61) > 0.18;
    match (is_there, x, y) {
        (true, ..) => opaque(shade(green, 0.8 + 0.4 * random(x, y, 62))),
        (_, 7, 8..) => [122, 92, 60, 255],
        (_, 8, 8..) => [100, 74, 48, 255],
        _ => [0; 4],
    }
}

fn lump(color: Color, x: i32, y: i32) -> [u8; 4] {
    let distance = (x * 2 - 15).pow(2) + (y * 2 - 16).pow(2);
    let edge = 90.0 + 50.0 * soft(x, y, 16);
    let light = 1.25 - (x + y) as f32 * 0.03;
    let [r, g, b] = rough(shade(color, light), x, y, 0.3);
    [r, g, b, if (distance as f32) < edge { 255 } else { 0 }]
}

/// A bar seen from above: a light top, a darker front and end.
fn ingot(color: Color, x: i32, y: i32) -> [u8; 4] {
    // Leaning to the right, like the tools.
    let row = y - 5;
    let start = 5 - row;
    let light = match (row, x - start) {
        (0..=3, 0..=8) => 1.05,
        (4..=6, _) if (2..=10).contains(&x) => 0.85,
        (0..=6, _) if (9..=12).contains(&(x - start)) && x <= 14 - row.max(3) + 3 => 0.72,
        _ => return [0; 4],
    };
    opaque(rough(shade(color, light), x, y, 0.08))
}

/// Two crossed blades and their handles.
fn shears(x: i32, y: i32) -> [u8; 4] {
    let (down, up) = (x - y, x + y - 15);
    let is_blade = y < 9 && (down.abs() < 2 || up.abs() < 2) && y > 1;
    let ring = |center: i32| (3..9).contains(&((x - center).pow(2) + (y - 11).pow(2)));
    match (is_blade, ring(4) || ring(11)) {
        (true, _) => opaque(shade(
            [206, 206, 204],
            if up.abs() < 2 { 1.0 } else { 0.86 },
        )),
        (_, true) => [110, 100, 92, 255],
        _ => [0; 4],
    }
}

/// A slice, with some fat on one side.
fn steak(meat: Color, fat: Color, x: i32, y: i32) -> [u8; 4] {
    let (across, down) = (x * 2 - 15 + (y - 8) / 2, y * 2 - 16);
    let distance = across * across + down * down * 2;
    if distance > 170 {
        return [0; 4];
    }
    let is_fat = distance > 118 && across + down < 4 || soft(x, y, 19) > 0.78;
    opaque(rough(if is_fat { fat } else { meat }, x, y, 0.12))
}

fn fish(skin: Color, x: i32, y: i32) -> [u8; 4] {
    let down = y * 2 - 16;
    let is_body = (x * 2 - 13).pow(2) * 2 / 5 + down.pow(2) * 2 < 58;
    let is_tail = (11..15).contains(&x) && down.abs() <= (x - 10) * 2;
    let light = 1.1 - down as f32 * 0.03;
    match (x, y) {
        (4, 7) => [32, 34, 40, 255],
        _ if is_body || is_tail => opaque(rough(shade(skin, light), x, y, 0.14)),
        _ => [0; 4],
    }
}

/// Meat around a bone.
fn leg(meat: Color, x: i32, y: i32) -> [u8; 4] {
    let distance = (x - 9).pow(2) + (y - 6).pow(2);
    let (along, aside) = (x + 15 - y, x - (15 - y));
    match (distance < 23, aside.abs() < 2 && (2..12).contains(&along)) {
        (true, _) => opaque(rough(shade(meat, 1.12 - distance as f32 * 0.01), x, y, 0.1)),
        (_, true) => [236, 228, 212, 255],
        _ => [0; 4],
    }
}

fn hide(color: Color, x: i32, y: i32) -> [u8; 4] {
    let is_inside = (3..13).contains(&x) && (3..13).contains(&y);
    let is_leg = (2..5).contains(&x.min(15 - x)) && (1..15).contains(&y) && !(6..10).contains(&y);
    let [r, g, b] = rough(color, x, y, 0.14);
    [r, g, b, if is_inside || is_leg { 255 } else { 0 }]
}

fn feather(x: i32, y: i32) -> [u8; 4] {
    let (along, aside) = (x + 15 - y, x - (15 - y));
    let is_quill = aside.abs() < 1 && (3..26).contains(&along);
    let width = if along > 22 { 27 - along } else { 4 };
    let is_vane = aside.abs() < width && (9..27).contains(&along);
    match (is_quill, is_vane) {
        (true, _) => [206, 202, 196, 255],
        (_, true) => [240, 240, 240, 255],
        _ => [0; 4],
    }
}

/// Leather, iron, gold and diamond.
pub const ARMOR_COLORS: [Color; 4] = [
    [156, 98, 62],
    [214, 212, 210],
    [240, 206, 98],
    [126, 212, 210],
];

fn armor(material: usize, place: usize, x: i32, y: i32) -> [u8; 4] {
    // The left half of 16 x 16: the right one is its mirror.
    const SHAPES: [[&str; 12]; 4] = [
        [
            "", "    ####", "   #####", "  ######", "  ######", "  ######", "  ###   ", "  ###   ",
            "  ###   ", "  ##    ", "", "",
        ],
        [
            " ###    ", "#####   ", "######  ", "########", "########", "  ######", "  ######",
            "  ######", "  ######", "  ######", "  ######", "   #####",
        ],
        [
            "  ######", "  ######", "  ######", "  ######", "  ####  ", "  ####  ", "  ####  ",
            "  ####  ", "  ####  ", "  ####  ", "  ####  ", "  ####  ",
        ],
        [
            "", "", "", "  ####  ", "  ####  ", "  ####  ", "  ####  ", " #####  ", "######  ",
            "######  ", "", "",
        ],
    ];
    let column = if x < 8 { x } else { 15 - x };
    let row = SHAPES[place].get((y - 2) as usize).copied().unwrap_or("");
    let at = |column: i32| row.as_bytes().get(column as usize) == Some(&b'#');
    // Darker on the right and near the edges.
    let edge = if at(column - 1) { 1.0 } else { 0.84 };
    let light = edge * if x < 8 { 1.04 } else { 0.92 };
    let [r, g, b] = rough(shade(ARMOR_COLORS[material], light), x, y, 0.12);
    [r, g, b, if at(column) { 255 } else { 0 }]
}

fn bucket(content: Option<Color>, x: i32, y: i32) -> [u8; 4] {
    let from_center = (x * 2 - 15).abs();
    // Wider at the top.
    let half = 13 - (y - 4) / 3 * 2;
    let is_there = (4..15).contains(&y) && from_center <= half;
    let is_inside = (5..7).contains(&y) && from_center < 11;
    let light = 1.1 - x as f32 * 0.025;
    match (is_there, is_inside, content) {
        (true, true, Some(color)) => opaque(rough(color, x, y, 0.12)),
        (true, true, None) => [92, 92, 96, 255],
        (true, ..) => opaque(rough(shade([200, 200, 202], light), x, y, 0.1)),
        _ => [0; 4],
    }
}

/// Round to drink, with a thin neck to throw.
fn bottle(block: Block, x: i32, y: i32) -> [u8; 4] {
    let is_splash = block.is_splash();
    let from_center = (x * 2 - 15).abs();
    let round = (x * 2 - 15).pow(2) + (y * 2 - 20).pow(2);
    let is_neck = (3..7).contains(&y) && from_center < 4;
    let is_lip = (if is_splash { 1..4 } else { 2..4 }).contains(&y) && from_center < 7;
    let color = match (block.effect(), block) {
        (Some(effect), _) => match effect {
            Effect::Speed => [124, 190, 214],
            Effect::Strength => [160, 48, 46],
            Effect::Healing => [236, 64, 72],
            Effect::Regeneration => [214, 104, 178],
            Effect::Poison => [92, 154, 62],
            Effect::FireResistance => [232, 156, 66],
            Effect::NightVision => [54, 64, 168],
            Effect::Weakness => [92, 98, 92],
            Effect::Slowness => [104, 122, 146],
            Effect::Harming => [88, 28, 44],
            Effect::Invisibility | Effect::Levitation | Effect::Absorption => [172, 182, 196],
            Effect::Wither => [58, 54, 60],
            Effect::Haste | Effect::Resistance | Effect::JumpBoost => [214, 206, 140],
            Effect::SlowFalling => [238, 214, 196],
        },
        (_, Block::GlassBottle) => [226, 236, 240],
        (_, Block::WaterBottle) => [70, 116, 206],
        (_, Block::HoneyBottle) => [238, 170, 58],
        _ => [84, 96, 178],
    };
    let is_empty = block == Block::GlassBottle;
    match round {
        _ if is_lip && is_splash => opaque(rough([196, 196, 200], x, y, 0.1)),
        _ if is_lip => opaque([176, 136, 92]),
        _ if is_neck => [206, 220, 226, 255],
        0..70 if (x, y) == (6, 8) || (x, y) == (5, 9) => [250, 252, 255, 255],
        0..70 if is_empty => [214, 228, 234, 90],
        0..70 => opaque(rough(color, x, y, 0.12)),
        70..130 => [196, 212, 220, 255],
        _ => [0; 4],
    }
}

/// Some powder.
fn heap(color: Color, x: i32, y: i32) -> [u8; 4] {
    let distance = (x * 2 - 15).pow(2) + (y * 2 - 20).pow(2) * 3;
    let is_there = distance < 150 && random(x, y, 23) > distance as f32 / 150.0 - 0.4;
    let [r, g, b] = rough(shade(color, 1.1 - y as f32 * 0.015), x, y, 0.4);
    [r, g, b, if is_there { 255 } else { 0 }]
}

fn bread(x: i32, y: i32) -> [u8; 4] {
    let (along, aside) = (x - y, x - (15 - y));
    let distance = along * along + aside * aside * 5;
    let is_cut = aside < 1 && along.rem_euclid(7) < 2 && aside > -4;
    let crust = rough([196, 142, 78], x, y, 0.14);
    match distance {
        0..150 => opaque(shade(crust, if is_cut { 1.2 } else { 1.0 })),
        _ => [0; 4],
    }
}

fn gem(color: Color, x: i32, y: i32) -> [u8; 4] {
    let from_center = (x * 2 - 15).abs();
    // Flat above, pointed below.
    let half = if y < 6 {
        7 + (y - 3) * 2
    } else {
        25 - y * 2 + 1
    };
    if !(3..14).contains(&y) || from_center > half {
        return [0; 4];
    }
    let light = match (y < 6, x * 2 < 15 - half / 3, x * 2 > 15 + half / 3) {
        (true, ..) => 1.15,
        (_, true, _) => 1.02,
        (_, _, true) => 0.8,
        _ => 0.92,
    };
    opaque(shade(color, light))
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
        (7, 6..) | (8 | 9, 11) | (5 | 6, 13) => [84, 124, 68, 255],
        _ => [84, 124, 68, 0],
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

/// Broken lines that go out from the center, further at each stage.
fn paint_cracks(stage: usize, x: i32, y: i32) -> [u8; 4] {
    const LINES: i32 = 7;
    let length = 3 + stage as i32 * 2;
    let is_crack = (0..LINES).any(|line| {
        let turn = line as f32 + random(line, 0, 12) * 0.7;
        (0..=length).any(|far| {
            let bend = (random(line, far / 2, 13) - 0.5) * 0.9;
            let angle = turn * std::f32::consts::TAU / LINES as f32 + bend;
            let place = |center: f32| (7.5 + center * far as f32).round() as i32;
            (x, y) == (place(angle.cos()), place(angle.sin()))
        })
    });
    [38, 34, 32, if is_crack { 255 } else { 0 }]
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
        Skin::Shirt => rough([70, 146, 152], x, y, 0.12),
        Skin::Trousers if y > 12 => [70, 70, 74],
        Skin::Trousers => rough([78, 82, 138], x, y, 0.12),
        Skin::ZombieFace => face([84, 134, 70], [20; 3], [10; 3], [50, 80, 44]),
        Skin::HuskFace => face([172, 146, 100], [30, 24, 18], [20, 14, 10], [120, 96, 62]),
        Skin::HuskHide => rough([172, 146, 100], x, y, 0.2),
        Skin::HuskShirt => rough([92, 70, 48], x, y, 0.3),
        Skin::ZombieArm => rough([84, 134, 70], x, y, 0.2),
        Skin::ZombieShirt => rough([58, 102, 108], x, y, 0.25),
        Skin::CreeperFace => match (x, y) {
            (3..=5 | 10..=12, 4..=6) | (6..=9, 7..=11) | (5 | 10, 9..=13) => [14, 20, 14],
            _ => rough([108, 164, 96], x, y, 0.3),
        },
        Skin::SheepFace => face([222, 196, 172], [250; 3], [30; 3], [206, 150, 140]),
        Skin::CowFace => match (x, y) {
            (5 | 10, 12) => [120, 96, 90],
            (3..=12, 11..=15) => rough([206, 188, 176], x, y, 0.06),
            (6..=9, 0..=8) => [236, 232, 226],
            _ => face([96, 72, 56], [250; 3], [24; 3], [96, 72, 56]),
        },
        // Large white patches.
        Skin::CowHide if soft(x, y, 18) > 0.62 => [236, 232, 226],
        Skin::CowHide => rough([96, 72, 56], x, y, 0.12),
        Skin::PigFace => match (x, y) {
            (6 | 9, 11) => [150, 84, 84],
            (4..=11, 9..=13) => [226, 146, 142],
            _ => face([236, 172, 166], [250; 3], [24; 3], [236, 172, 166]),
        },
        Skin::WolfFace | Skin::AngryWolfFace => match (x, y) {
            (4 | 11, 7 | 8) if skin == Skin::AngryWolfFace => [186, 44, 36],
            (4 | 11, 7 | 8) => [44, 36, 32],
            (3 | 12, 7 | 8) => [240, 238, 232],
            // Darker between the ears.
            (5..=10, 0..=5) => rough([186, 178, 170], x, y, 0.1),
            _ => rough([216, 210, 204], x, y, 0.08),
        },
        Skin::WolfHide => rough([210, 204, 198], x, y, 0.12),
        Skin::PigHide => rough([236, 172, 166], x, y, 0.07),
        // Pink, and green where it is rotten.
        Skin::PiglinFace => match (x, y) {
            (2 | 3 | 12 | 13, 7 | 8) => [240; 3],
            (4 | 11, 7 | 8) => [40, 32, 32],
            _ if soft(x, y, 31) > 0.6 => rough([112, 136, 84], x, y, 0.2),
            _ => rough([226, 152, 142], x, y, 0.12),
        },
        Skin::PiglinHide if soft(x, y, 31) > 0.6 => rough([112, 136, 84], x, y, 0.2),
        Skin::PiglinHide => rough([226, 152, 142], x, y, 0.12),
        Skin::GhastFace => match (x, y) {
            (3..=5 | 10..=12, 6) | (6..=9, 11) => [96, 92, 92],
            (4 | 11, 7..=9) => [188, 184, 186],
            _ => rough([238, 238, 238], x, y, 0.08),
        },
        Skin::GhastOpenFace => match (x, y) {
            (3..=5 | 10..=12, 5..=7) => [176, 52, 44],
            (6..=9, 10..=13) => [92, 44, 44],
            _ => rough([238, 238, 238], x, y, 0.08),
        },
        Skin::GhastHide => rough([238, 238, 238], x, y, 0.08),
        Skin::BlazeFace => match (x, y) {
            (3..=5 | 10..=12, 7 | 8) => [70, 36, 16],
            (4..=11, 12) => [150, 86, 24],
            _ => rough([240, 188, 66], x, y, 0.3),
        },
        Skin::BlazeHide => rough([240, 180, 58], x, y, 0.35),
        Skin::SlimeFace => match (x, y) {
            (3..=5 | 10..=12, 4..=6) | (9 | 10, 11) => [46, 84, 42],
            _ => paint_skin(Skin::SlimeHide, x, y),
        },
        Skin::SlimeHide => {
            let is_edge = x == 0 || y == 0 || x == 15 || y == 15;
            rough(
                if is_edge {
                    [92, 158, 82]
                } else {
                    [122, 190, 106]
                },
                x,
                y,
                0.12,
            )
        }
        Skin::DragonFace => match (x, y) {
            (3 | 12, 6 | 7) => [160, 40, 200],
            (1..=4 | 11..=14, 6 | 7) => [224, 122, 250],
            _ => rough([34, 32, 38], x, y, 0.4),
        },
        Skin::DragonHide => {
            // Scales.
            let shift = if y / 3 % 2 == 0 { 0 } else { 2 };
            let is_edge = y % 3 == 2 || (x + shift) % 4 == 3;
            let color = if is_edge { [24, 22, 28] } else { [42, 40, 48] };
            rough(color, x, y, 0.3)
        }
        Skin::DragonWing => {
            let color = if x % 5 == 0 {
                [60, 56, 66]
            } else {
                [38, 36, 44]
            };
            rough(color, x, y, 0.2)
        }
        Skin::DragonFin => rough([112, 108, 120], x, y, 0.25),
        Skin::Crystal => rough([242, 142, 226], x, y, 0.3),
        Skin::VillagerFace => match (x, y) {
            (3..=12, 5) => [84, 62, 48],
            (3 | 12, 7) => [236; 3],
            (4 | 11, 7) => [58, 128, 72],
            _ => rough([200, 152, 122], x, y, 0.1),
        },
        Skin::VillagerHead => rough([194, 146, 116], x, y, 0.1),
        Skin::Robe => {
            let fold = if x % 5 == 2 { 0.84 } else { 1.0 };
            rough(shade([236; 3], fold), x, y, 0.12)
        }
        Skin::GolemFace => match (x, y) {
            (2..=13, 5) => [120, 108, 98],
            (3..=4 | 11..=12, 7) => [172, 50, 42],
            _ => rough([206, 196, 184], x, y, 0.1),
        },
        Skin::GolemHide => {
            // Some moss, and cracks.
            let is_vine = random(x / 2, y / 5, 57) > 0.93 && (x + y) % 3 != 0;
            let is_crack = random(x, y / 3, 58) > 0.97;
            match (is_vine, is_crack) {
                (true, _) => rough([118, 146, 92], x, y, 0.2),
                (_, true) => [164, 154, 144],
                _ => rough([204, 194, 182], x, y, 0.12),
            }
        }
        Skin::Armor => rough([236; 3], x, y, 0.16),
        Skin::Bones => rough([206, 206, 200], x, y, 0.14),
        Skin::Ribs => match (x, y) {
            (6..=9, _) => rough([206, 206, 200], x, y, 0.14),
            (1..=14, 1 | 2 | 5 | 6 | 9 | 10) => rough([198, 198, 192], x, y, 0.14),
            _ => [84, 84, 84],
        },
        Skin::WitherFace => match (x, y) {
            (2..=5 | 10..=13, 6..=8) => [214, 222, 232],
            (7 | 8, 9 | 10) => [22, 22, 24],
            (3..=12, 12) => [150, 154, 162],
            _ => rough([54, 52, 58], x, y, 0.25),
        },
        Skin::WitherHide => rough([54, 52, 58], x, y, 0.25),
        Skin::WitherSkullFace => match (x, y) {
            (2..=5 | 10..=13, 6..=8) | (7 | 8, 9 | 10) => [18, 18, 20],
            (3..=12, 12) => [104, 102, 108],
            _ => rough([54, 52, 58], x, y, 0.25),
        },
        Skin::SkeletonFace => match (x, y) {
            (2..=5 | 10..=13, 6..=8) => [48, 48, 50],
            (7 | 8, 9 | 10) => [96, 96, 96],
            (3..=12, 12) => [84, 84, 84],
            _ => rough([206, 206, 200], x, y, 0.14),
        },
        Skin::SpiderFace => match (x, y) {
            (3..=5 | 10..=12, 6..=8) | (1 | 14, 5) | (6 | 9, 3) => [196, 52, 48],
            (4 | 5 | 10 | 11, 13..) => [150, 140, 130],
            _ => rough([66, 58, 54], x, y, 0.35),
        },
        Skin::SpiderHide => rough([66, 58, 54], x, y, 0.35),
        Skin::EndermanFace => match (x, y) {
            (6 | 9, 9 | 10) => [170, 70, 200],
            (2..=5 | 10..=13, 9 | 10) => [226, 150, 240],
            _ => rough([30, 28, 36], x, y, 0.2),
        },
        Skin::EndermanHide => rough([30, 28, 36], x, y, 0.2),
        Skin::ShornSheep => rough([222, 196, 172], x, y, 0.08),
        Skin::CreeperBody => rough([108, 164, 96], x, y, 0.3),
        _ => [255; 3],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dials_turn_without_changing_their_outline() {
        let image = |block, angle| paint(&|x, y| paint_dial(block, angle, x, y));
        let is_red = |angle, x: usize, y: usize| image(Block::Compass, angle)[y * 16 + x][0] == 206;
        let quarter = std::f32::consts::FRAC_PI_2;
        assert!(is_red(0.0, 7, 3) && !is_red(0.0, 12, 7) && !is_red(0.0, 7, 12));
        assert!(is_red(quarter, 12, 7) && !is_red(quarter, 7, 3));
        for block in DIALS {
            let holes = |angle| image(block, angle).iter().map(|p| p[3]).collect::<Vec<_>>();
            assert_eq!(holes(0.0), holes(1.0));
        }
    }

    #[test]
    fn all_images_fit() {
        let last = map_layer(MAP_TILES);
        // What fits in a vertex, see mesh.rs. All desktop cards take 2048.
        assert!(last <= 2048, "{last}");
        assert_eq!(
            block_layer(Block::Coal, IVec3::Y),
            block_layer(Block::Coal, IVec3::X)
        );
        assert_ne!(
            block_layer(Block::Grass, IVec3::Y),
            block_layer(Block::Grass, IVec3::X)
        );
    }
}
