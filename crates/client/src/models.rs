//! Everything made of boxes that move: players, monsters, items, our own hand.

use glam::{DVec3, IVec3, Mat4, Quat, Vec3};
use protocol::{Armor, EntityKind, Species};
use world::{Block, COLORS, FACINGS, World};

use crate::{
    creatures::Creature,
    font,
    gpu::{self, PipelineOptions, SURFACE_TARGETS},
    lamp_light::Light,
    mesh::FACES,
    particles::Particle,
    textures::{ARMOR_COLORS, Skin, block_layer, item_pixels, letter_layer},
};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    /// Relative to the corner of the camera's chunk.
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    /// The layer in 16 bits, then the light of torches in 8.
    texture: u32,
    /// The color, and the light of the sky.
    tint_and_sky: [u8; 4],
}

type Tint = [u8; 3];
const NO_TINT: Tint = [255; 3];
const HURT_TINT: Tint = [255, 110, 110];
const CHARGED_TINT: Tint = [150, 205, 255];

/// The boxes to draw this frame.
#[derive(Default)]
pub struct Boxes {
    vertices: Vec<Vertex>,
    /// How many of the first ones throw no shadow: our hand, and lines.
    without_shadow: usize,
}

/// Without an image.
fn white(light: Light) -> Look {
    Look {
        front: Skin::White.layer(),
        rest: Skin::White.layer(),
        tint: NO_TINT,
        light,
    }
}

impl Boxes {
    /// Boxes added after this throw a shadow.
    pub fn start_shadows(&mut self) {
        self.without_shadow = self.vertices.len();
    }
}

/// Which image goes on a box: one in front, one everywhere else.
#[derive(Clone, Copy)]
struct Look {
    front: u16,
    rest: u16,
    tint: Tint,
    light: Light,
}

impl Boxes {
    fn add(
        &mut self,
        transform: Mat4,
        min: Vec3,
        max: Vec3,
        layer: impl Fn(IVec3) -> u16,
        look: Look,
    ) {
        let center = (min + max) / 2.0;
        let half = (max - min) / 2.0;
        let [r, g, b] = look.tint;
        for face in &FACES {
            let [out, right, up] = [face.out, face.right, face.up].map(IVec3::as_vec3);
            let corner = |u: f32, v: f32| {
                let offset = out + right * (2.0 * u - 1.0) + up * (2.0 * v - 1.0);
                Vertex {
                    position: transform
                        .transform_point3(center + offset * half)
                        .to_array(),
                    normal: transform
                        .transform_vector3(out)
                        .normalize_or_zero()
                        .to_array(),
                    uv: [u, 1.0 - v],
                    texture: layer(face.out) as u32 | (look.light.lamp as u32) << 16,
                    tint_and_sky: [r, g, b, look.light.sky],
                }
            };
            let [a, b, c, d] = [
                corner(0.0, 0.0),
                corner(1.0, 0.0),
                corner(1.0, 1.0),
                corner(0.0, 1.0),
            ];
            self.vertices.extend([a, b, c, a, c, d]);
        }
    }

    /// A part of a body. Its front is toward -z.
    fn part(&mut self, transform: Mat4, min: Vec3, max: Vec3, look: Look) {
        let layer = |out| {
            if out == IVec3::NEG_Z {
                look.front
            } else {
                look.rest
            }
        };
        self.add(transform, min, max, layer, look);
    }

    /// A small cube for each pixel, so that tools have a thickness.
    fn item(&mut self, transform: Mat4, item: Block, size: f32, light: Light) {
        let pixel = size / 16.0;
        let layer = block_layer(item, IVec3::X);
        let look = Look {
            front: layer,
            rest: layer,
            tint: NO_TINT,
            light,
        };
        for (x, y) in item_pixels(item) {
            let (x, y) = (x as f32, y as f32);
            let corner = Vec3::new(x - 8.0, 7.0 - y, -0.5) * pixel;
            let start = self.vertices.len();
            self.part(transform, corner, corner + pixel, look);
            for vertex in &mut self.vertices[start..] {
                vertex.uv = [(x + 0.5) / 16.0, (y + 0.5) / 16.0];
            }
        }
    }

    fn block(&mut self, transform: Mat4, block: Block, size: f32, light: Light) {
        if block.is_flat() {
            return self.item(transform, block, size, light);
        }
        let half = Vec3::splat(size / 2.0);
        let look = Look {
            front: 0,
            rest: 0,
            tint: NO_TINT,
            light,
        };
        self.add(transform, -half, half, |out| block_layer(block, out), look);
    }

    /// Half a door or half a bed. `turn` is in quarters.
    pub fn furniture(
        &mut self,
        block: Block,
        turn: usize,
        place: IVec3,
        camera_chunk_corner: DVec3,
        light: Light,
    ) {
        const LEG: f32 = 3.0 / 16.0;
        let middle = place.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        let transform = Mat4::from_translation((middle - camera_chunk_corner).as_vec3())
            * Mat4::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
        let mut part = |min: [f32; 3], max: [f32; 3], layer| {
            let look = Look {
                front: layer,
                rest: layer,
                tint: NO_TINT,
                light,
            };
            self.part(transform, min.into(), max.into(), look);
        };
        let (first, second) = (
            block_layer(block, IVec3::Y),
            block_layer(block, IVec3::NEG_Y),
        );
        if block == Block::Beacon {
            // A star in a glass box, on obsidian.
            let obsidian = block_layer(Block::Obsidian, IVec3::Y);
            part([-0.375, 0.01, -0.375], [0.375, 0.19, 0.375], obsidian);
            part([-0.3, 0.19, -0.3], [0.3, 0.8, 0.3], second);
            return part(
                [-0.5, 0.0, -0.5],
                [0.5, 1.0, 0.5],
                block_layer(Block::Glass, IVec3::Y),
            );
        }
        if block == Block::EndPortal {
            return part([-0.5, 0.0, -0.5], [0.5, 0.75, 0.5], first);
        }
        if block.is_portal() {
            let (wide, thin) = ([0.5, 1.0, 0.1], [-0.5, 0.0, -0.1]);
            let swap = |[x, y, z]: [f32; 3]| [z, y, x];
            if block == Block::Portal {
                part(thin, wide, first);
            } else {
                part(swap(thin), swap(wide), first);
            }
            return;
        }
        if matches!(block.base(), Block::Torch | Block::RedstoneTorch) {
            // Leaning out of the wall behind it.
            let stick = transform
                * Mat4::from_translation(Vec3::new(0.0, 0.2, -0.47))
                * Mat4::from_rotation_x(0.38);
            let mut part = |bottom: f32, top: f32, block, light| {
                // The top of redstone is plain.
                let layer = block_layer(block, IVec3::Y);
                let look = Look {
                    front: layer,
                    rest: layer,
                    tint: NO_TINT,
                    light,
                };
                let half = 1.0 / 16.0;
                let (min, max) = (Vec3::new(-half, bottom, -half), Vec3::new(half, top, half));
                self.part(stick, min, max, look);
            };
            part(0.0, 0.5, Block::Planks, light);
            return match (block.base(), block.is_on()) {
                (Block::Torch, _) => part(0.5, 0.625, Block::Glowstone, Light::FULL),
                (_, true) => part(0.5, 0.625, Block::Redstone, Light::FULL),
                (_, false) => part(0.5, 0.625, Block::RedstoneLamp, light),
            };
        }
        if block.is_door() {
            let is_top = block.other_half() == Some(IVec3::NEG_Y);
            let layer = if is_top { second } else { first };
            if block.is_open_door() {
                part([-0.5, 0.0, -0.5], [LEG - 0.5, 1.0, 0.5], layer);
            } else {
                part([-0.5, 0.0, 0.5 - LEG], [0.5, 1.0, 0.5], layer);
            }
            return;
        }
        // The pillow is toward +z.
        let is_head = block.other_half() == Some(-block.facing());
        let end = if is_head { 0.5 - LEG } else { -0.5 };
        part([-0.5, 0.0, end], [LEG - 0.5, LEG, end + LEG], second);
        part([0.5 - LEG, 0.0, end], [0.5, LEG, end + LEG], second);
        part([-0.5, LEG, -0.5], [0.5, 0.32, 0.5], second);
        part([-0.49, 0.32, -0.5], [0.49, 0.56, 0.5], first);
        if is_head {
            let white = Skin::White.layer();
            part([-0.4, 0.5, 0.02], [0.4, 0.66, 0.44], white);
        }
    }

    /// On its foot, or on the wall behind it. `text` is what it says.
    pub fn sign(
        &mut self,
        block: Block,
        place: IVec3,
        text: &str,
        camera_chunk_corner: DVec3,
        light: Light,
    ) {
        /// Of a pixel of a letter.
        const PIXEL: f32 = 0.0098;
        let middle = place.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        let turn = block.turn().unwrap_or(0) as f32;
        let transform = Mat4::from_translation((middle - camera_chunk_corner).as_vec3())
            * Mat4::from_rotation_y(turn * std::f32::consts::FRAC_PI_2);
        let planks = block_layer(Block::Planks, IVec3::Y);
        let look = Look {
            front: planks,
            rest: planks,
            tint: NO_TINT,
            light,
        };
        let (bottom, back) = match block.is_hung() {
            true => (0.27, -0.5),
            false => (0.5, -0.04),
        };
        let front = back + 0.08;
        let (min, max) = (
            Vec3::new(-0.48, bottom, back),
            Vec3::new(0.48, bottom + 0.48, front),
        );
        // Plain, or the letters would be hard to read.
        let white = Skin::White.layer();
        let board = Look {
            front: white,
            rest: white,
            tint: [122, 78, 34],
            light,
        };
        self.part(transform, min, max, board);
        if !block.is_hung() {
            let (min, max) = (
                Vec3::new(-0.04, 0.0, -0.035),
                Vec3::new(0.04, bottom, 0.035),
            );
            self.part(transform, min, max, look);
        }
        let (width, height) = (font::LETTER_WIDTH as f32, font::LETTER_HEIGHT as f32);
        let normal = transform.transform_vector3(Vec3::Z).to_array();
        for (row, line) in text.lines().enumerate() {
            let top = bottom + 0.45 - row as f32 * 11.0 * PIXEL;
            // The last pixel of a letter is empty.
            let left = -(line.len() as f32 * width - 1.0) / 2.0 * PIXEL;
            for (i, letter) in line
                .chars()
                .enumerate()
                .filter(|(_, letter)| *letter != ' ')
            {
                let layer = letter_layer(letter);
                let corner = |right: f32, down: f32| Vertex {
                    position: transform
                        .transform_point3(Vec3::new(
                            left + (i as f32 + right) * width * PIXEL,
                            top - down * height * PIXEL,
                            front + 0.003,
                        ))
                        .to_array(),
                    normal,
                    uv: [right * width / 16.0, down * height / 16.0],
                    texture: layer as u32 | (light.lamp as u32) << 16,
                    tint_and_sky: [24, 18, 14, light.sky],
                };
                let [a, b, c, d] = [
                    corner(0.0, 1.0),
                    corner(1.0, 1.0),
                    corner(1.0, 0.0),
                    corner(0.0, 0.0),
                ];
                self.vertices.extend([a, b, c, a, c, d]);
            }
        }
    }

    /// Redstone: what lies on the ground, and pistons.
    pub fn circuit(
        &mut self,
        world: &World,
        place: IVec3,
        camera_chunk_corner: DVec3,
        light: Light,
    ) {
        const PIXEL: f32 = 1.0 / 16.0;
        const OFF: Tint = [70; 3];
        let block = world.block(place);
        let is_on = block.is_on();
        let middle = place.as_dvec3() + DVec3::new(0.5, 0.0, 0.5);
        let ground = Mat4::from_translation((middle - camera_chunk_corner).as_vec3());
        let quarter = std::f32::consts::FRAC_PI_2;
        // On a wall, up is away from it.
        let ground = match block.is_hung() {
            true => {
                ground
                    * Mat4::from_rotation_y(block.turn().unwrap_or(0) as f32 * quarter)
                    * Mat4::from_translation(Vec3::new(0.0, 0.5, -0.5))
                    * Mat4::from_rotation_x(quarter)
            }
            false => ground,
        };
        let turn =
            |turn: usize| ground * Mat4::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
        let [stone, cobble, wood] = [Block::Stone, Block::Cobblestone, Block::Planks]
            .map(|block| block_layer(block, IVec3::X));
        let red = block_layer(Block::Redstone, IVec3::Y);
        // Power shines a little.
        let red_light = Light {
            lamp: light.lamp.max(if is_on { 170 } else { 0 }),
            ..light
        };
        let red_tint = if is_on { NO_TINT } else { OFF };
        let mut part = |transform: Mat4, min: [f32; 3], max: [f32; 3], layer| {
            let is_red = layer == red;
            let look = Look {
                front: layer,
                rest: layer,
                tint: if is_red { red_tint } else { NO_TINT },
                light: if is_red { red_light } else { light },
            };
            let [min, max] = [min, max].map(|corner| Vec3::from(corner) * PIXEL);
            self.part(transform, min, max, look);
        };
        match block.base() {
            Block::Redstone => {
                part(ground, [-2.0, 0.0, -2.0], [2.0, 0.4, 2.0], red);
                let arms = world::dust_arms(world, place);
                for (side, _) in arms.iter().enumerate().filter(|(_, goes)| **goes) {
                    let to_side = turn(side);
                    part(to_side, [-1.0, 0.0, 2.0], [1.0, 0.3, 8.0], red);
                    let beside = place + FACINGS[side];
                    let climbs = world.block(beside).is_opaque()
                        && world.block(beside + IVec3::Y).base() == Block::Redstone
                        && !world.block(place + IVec3::Y).is_opaque();
                    if climbs {
                        part(to_side, [-1.0, 0.0, 7.7], [1.0, 16.3, 8.0], red);
                    }
                }
            }
            Block::StonePressurePlate => {
                let top = if is_on { 0.4 } else { 1.0 };
                part(ground, [-7.0, 0.0, -7.0], [7.0, top, 7.0], stone);
            }
            Block::StoneButton => {
                let top = if is_on { 1.0 } else { 2.0 };
                part(ground, [-3.0, 0.0, -2.0], [3.0, top, 2.0], stone);
            }
            Block::Lever => {
                part(ground, [-3.0, 0.0, -4.0], [3.0, 3.0, 4.0], cobble);
                let angle = if is_on { 0.7 } else { -0.7 };
                let stick = ground
                    * Mat4::from_translation(Vec3::Y * 2.0 * PIXEL)
                    * Mat4::from_rotation_x(angle);
                part(stick, [-1.0, 0.0, -1.0], [1.0, 9.0, 1.0], wood);
            }
            Block::Comparator => {
                let to_front = turn(block.turn().unwrap_or(0));
                part(to_front, [-8.0, 0.0, -8.0], [8.0, 2.0, 8.0], stone);
                let is_subtracting = block.other_mode().switched(false)
                    == Block::Comparator.facing_to(block.facing());
                // The one in front is up when it subtracts.
                let front = if is_subtracting { 3.0 } else { 0.0 };
                for (x, z, height) in [(-3.0, -5.0, 3.0), (3.0, -5.0, 3.0), (0.0, 5.0, front)] {
                    let top = 2.0 + height;
                    part(
                        to_front,
                        [x - 1.0, 2.0, z - 1.0],
                        [x + 1.0, top, z + 1.0],
                        wood,
                    );
                    part(
                        to_front,
                        [x - 1.1, top, z - 1.1],
                        [x + 1.1, top + 2.2, z + 1.1],
                        red,
                    );
                }
            }
            Block::RedstoneRepeater => {
                let to_front = turn(block.turn().unwrap_or(0));
                part(to_front, [-8.0, 0.0, -8.0], [8.0, 2.0, 8.0], stone);
                part(to_front, [-1.0, 2.0, -6.0], [1.0, 2.3, 6.0], red);
                // Further apart when it waits longer.
                let back = 4.0 - 2.0 * block.delay().unwrap_or(1) as f32;
                let is_locked = world::is_locked(world, place);
                if is_locked {
                    // A bar instead of the torch at the back.
                    part(
                        to_front,
                        [-6.0, 2.0, back - 1.0],
                        [6.0, 4.0, back + 1.0],
                        cobble,
                    );
                }
                for z in [back, 5.0].into_iter().skip(is_locked as usize) {
                    part(to_front, [-1.0, 2.0, z - 1.0], [1.0, 5.0, z + 1.0], wood);
                    part(to_front, [-1.1, 5.0, z - 1.1], [1.1, 7.2, z + 1.1], red);
                }
            }
            _ => {
                let front = match block.facing() {
                    IVec3::Y => Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2),
                    IVec3::NEG_Y => Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2),
                    _ => Mat4::from_rotation_y(
                        block.turn().unwrap_or(0) as f32 * std::f32::consts::FRAC_PI_2,
                    ),
                };
                let center = ground * Mat4::from_translation(Vec3::Y * 0.5) * front;
                if block.base() == Block::Observer {
                    let face = block_layer(Block::Observer, IVec3::Z);
                    part(center, [-8.0, -8.0, -8.0], [8.0, 8.0, 7.0], cobble);
                    part(center, [-8.0, -8.0, 7.0], [8.0, 8.0, 8.0], face);
                    part(center, [-2.0, -2.0, -8.2], [2.0, 2.0, -8.0], red);
                    return;
                }
                let base = match block.is_piston_head() {
                    true => world.block(place - block.facing()),
                    false => block,
                };
                let face = block_layer(base.base(), IVec3::Z);
                if !block.is_piston_head() {
                    part(center, [-8.0, -8.0, -8.0], [8.0, 8.0, 4.0], cobble);
                    if world::is_extended(world, place) {
                        return;
                    }
                } else {
                    part(center, [-2.0, -2.0, -12.0], [2.0, 2.0, 4.0], wood);
                }
                part(center, [-8.0, -8.0, 4.0], [8.0, 8.0, 8.0], face);
            }
        }
    }

    /// The light that goes from a crystal to the dragon.
    pub fn beam(&mut self, from: DVec3, to: DVec3, camera_chunk_corner: DVec3) {
        let start = (from - camera_chunk_corner).as_vec3() + Vec3::Y * 1.1;
        let end = (to - camera_chunk_corner).as_vec3() + Vec3::Y * 1.6;
        let layer = Skin::Crystal.layer();
        let look = Look {
            front: layer,
            rest: layer,
            tint: NO_TINT,
            light: Light::FULL,
        };
        self.stretch(start, end, 0.09, look);
    }

    /// Up to the sky, from a beacon.
    pub fn sky_beam(&mut self, beacon: IVec3, camera_chunk_corner: DVec3) {
        let foot = beacon.as_dvec3() + DVec3::new(0.5, 0.2, 0.5) - camera_chunk_corner;
        let look = Look {
            front: Skin::White.layer(),
            rest: Skin::White.layer(),
            tint: [206, 244, 246],
            light: Light::FULL,
        };
        let foot = foot.as_vec3();
        self.stretch(foot, foot + Vec3::Y * 250.0, 0.14, look);
    }

    fn stretch(&mut self, start: Vec3, end: Vec3, half: f32, look: Look) {
        let line = end - start;
        let turn = glam::Quat::from_rotation_arc(Vec3::Z, line.normalize_or(Vec3::Z));
        self.part(
            Mat4::from_translation(start) * Mat4::from_quat(turn),
            Vec3::new(-half, -half, 0.0),
            Vec3::new(half, half, line.length()),
            look,
        );
    }

    /// Of someone who fishes: it hangs a bit.
    pub fn line(&mut self, from: DVec3, to: DVec3, camera_chunk_corner: DVec3, light: Light) {
        const PIECES: u32 = 8;
        let white = Skin::White.layer();
        let look = Look {
            front: white,
            rest: white,
            tint: [30, 30, 32],
            light,
        };
        let from = (from - camera_chunk_corner).as_vec3();
        let to = (to - camera_chunk_corner).as_vec3();
        let sag = (from.distance(to) * 0.08).min(0.8);
        let at = |piece: u32| {
            let part = piece as f32 / PIECES as f32;
            from.lerp(to, part) - Vec3::Y * sag * 4.0 * part * (1.0 - part)
        };
        for piece in 0..PIECES {
            // Thin close to our eyes, but still there far away.
            let half = 0.002 + 0.008 * piece as f32 / PIECES as f32;
            self.stretch(at(piece), at(piece + 1), half, look);
        }
    }

    /// Black lines around the block we point at.
    pub fn outline(&mut self, (min, max): (DVec3, DVec3), camera_chunk_corner: DVec3) {
        const THICKNESS: f32 = 0.012;
        let corner = (min - camera_chunk_corner).as_vec3();
        let size = (max - min).as_vec3();
        let look = Look {
            front: Skin::White.layer(),
            rest: Skin::White.layer(),
            tint: [0; 3],
            light: Light::DAY,
        };
        for axis in 0..3 {
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let mut start = Vec3::ZERO;
                start[(axis + 1) % 3] = a;
                start[(axis + 2) % 3] = b;
                let mut end = start;
                end[axis] = 1.0;
                self.part(
                    Mat4::from_translation(corner),
                    start * size - THICKNESS,
                    end * size + THICKNESS,
                    look,
                );
            }
        }
    }

    /// Cracks over a block. `broken` goes from 0 to 1.
    pub fn cracks(
        &mut self,
        (min, max): (DVec3, DVec3),
        camera_chunk_corner: DVec3,
        broken: f64,
        light: Light,
    ) {
        const ABOVE: f32 = 0.003;
        let stage = (broken * Skin::CRACKS.len() as f64) as usize;
        let layer = Skin::CRACKS[stage.min(Skin::CRACKS.len() - 1)].layer();
        let corner = (min - camera_chunk_corner).as_vec3();
        let look = Look {
            front: layer,
            rest: layer,
            tint: NO_TINT,
            light,
        };
        self.part(
            Mat4::from_translation(corner),
            Vec3::splat(-ABOVE),
            (max - min).as_vec3() + ABOVE,
            look,
        );
    }

    pub fn particle(&mut self, particle: &Particle, camera_chunk_corner: DVec3) {
        let place = (particle.position - camera_chunk_corner).as_vec3();
        let transform = Mat4::from_translation(place);
        let look = Look {
            front: 0,
            rest: 0,
            tint: NO_TINT,
            light: particle.light,
        };
        let half = Vec3::splat(particle.size / 2.0);
        // Those of plants look better as thin cards.
        let half = if particle.block.needs_floor() {
            half.with_z(0.01)
        } else {
            half
        };
        let layer = |out| block_layer(particle.block, out);
        self.add(transform, -half, half, layer, look);
    }

    /// Of rain, or a flake of snow.
    pub fn raindrop(&mut self, place: DVec3, is_snow: bool, camera_chunk_corner: DVec3) {
        let place = Mat4::from_translation((place - camera_chunk_corner).as_vec3());
        let (half, tint) = if is_snow {
            (Vec3::splat(0.035), [250, 250, 252])
        } else {
            (Vec3::new(0.007, 0.3, 0.007), [150, 172, 206])
        };
        self.part(
            place,
            -half,
            half,
            Look {
                tint,
                ..white(Light::DAY)
            },
        );
    }

    /// Lightning, from the clouds to there.
    pub fn bolt(&mut self, place: DVec3, camera_chunk_corner: DVec3) {
        const HEIGHT: f32 = 12.0;
        let mut from = (place - camera_chunk_corner).as_vec3();
        let look = Look {
            tint: [226, 232, 255],
            ..white(Light::FULL)
        };
        // Always the same for one place, or it would shake.
        let mut luck = (place.x * 31.0 + place.z * 17.0) as i64 as u32;
        for _ in 0..10 {
            luck = luck.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let side = |shift: u32| (luck >> shift & 15) as f32 / 15.0 - 0.5;
            let to = from + Vec3::new(side(8) * 7.0, HEIGHT, side(16) * 7.0);
            let line = to - from;
            let turn = Quat::from_rotation_arc(Vec3::Y, line.normalize());
            let half = Vec3::new(0.3, line.length() / 2.0, 0.3);
            let middle = Mat4::from_rotation_translation(turn, (from + to) / 2.0);
            self.part(middle, -half, half, look);
            from = to;
        }
    }

    /// Our own arm, or what it holds. `swing` goes from 0 to 1 during a hit.
    pub fn hand(
        &mut self,
        from_camera: Mat4,
        held: Option<Block>,
        swing: f32,
        guards: bool,
        light: Light,
    ) {
        let hit = (swing * std::f32::consts::PI).sin();
        let place = from_camera
            * Mat4::from_translation(Vec3::new(0.42 - hit * 0.2, -0.36 + hit * 0.12, -0.75))
            * Mat4::from_rotation_x(-hit * 1.1);
        match held {
            Some(Block::Shield) => self.held_shield(from_camera, 1.0, guards, light),
            // Tools point forward.
            Some(block) if block.is_flat() => {
                let turn = Mat4::from_rotation_y(1.2) * Mat4::from_rotation_z(0.1);
                let grip = Mat4::from_translation(Vec3::new(0.12, 0.14, 0.0));
                self.item(place * turn * grip, block, 0.55, light);
            }
            Some(block) => self.block(place * Mat4::from_rotation_y(0.7), block, 0.28, light),
            None => {
                let look = Look {
                    front: Skin::Arm.layer(),
                    rest: Skin::Arm.layer(),
                    tint: NO_TINT,
                    light,
                };
                self.part(
                    place * Mat4::from_rotation_y(0.35) * Mat4::from_rotation_x(0.5),
                    Vec3::new(-0.08, -0.08, -0.1),
                    Vec3::new(0.08, 0.08, 0.6),
                    look,
                );
            }
        }
    }

    /// On the left of our eyes.
    pub fn other_hand(&mut self, from_camera: Mat4, held: Block, guards: bool, light: Light) {
        let place = from_camera * Mat4::from_translation(Vec3::new(-0.42, -0.36, -0.75));
        match held {
            Block::Air => {}
            Block::Shield => self.held_shield(from_camera, -1.0, guards, light),
            _ if held.is_flat() => {
                let turn = Mat4::from_rotation_y(1.9) * Mat4::from_rotation_z(0.1);
                let grip = Mat4::from_translation(Vec3::new(0.12, 0.14, 0.0));
                self.item(place * turn * grip, held, 0.55, light);
            }
            _ => self.block(place * Mat4::from_rotation_y(-0.7), held, 0.28, light),
        }
    }

    /// Before our eyes. `side` is -1 on the left.
    fn held_shield(&mut self, from_camera: Mat4, side: f32, guards: bool, light: Light) {
        let (place, turn) = if guards {
            (Vec3::new(0.3 * side, -0.52, -0.74), -0.2)
        } else {
            (Vec3::new(0.8 * side, -0.84, -0.9), -0.9)
        };
        let place = Mat4::from_translation(place) * Mat4::from_rotation_y(turn * side);
        let look = Look {
            front: 0,
            rest: 0,
            tint: NO_TINT,
            light,
        };
        self.shield(from_camera * place, 0.8, look);
    }

    /// Of wood with an iron rim, its front toward -z.
    fn shield(&mut self, transform: Mat4, size: f32, look: Look) {
        let transform = transform * Mat4::from_scale(Vec3::splat(size));
        let (half, high) = (0.32, 0.5);
        let wood = Look {
            front: block_layer(Block::Planks, IVec3::X),
            rest: block_layer(Block::Planks, IVec3::X),
            ..look
        };
        let min = Vec3::new(-half, -high, -0.03);
        self.part(transform, min, -min, wood);
        let iron = Look {
            front: Skin::White.layer(),
            rest: Skin::White.layer(),
            tint: match look.tint {
                NO_TINT => [150, 152, 158],
                hurt => hurt,
            },
            ..look
        };
        let rim = 0.05;
        for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let middle = Vec3::new(x * half, y * high, 0.0);
            let side = match x == 0.0 {
                true => Vec3::new(half + rim, rim, 0.05),
                false => Vec3::new(rim, high + rim, 0.05),
            };
            self.part(transform, middle - side, middle + side, iron);
        }
        let boss = Vec3::new(0.09, 0.09, 0.0);
        self.part(
            transform,
            -boss - Vec3::Z * 0.09,
            boss - Vec3::Z * 0.03,
            iron,
        );
        // To hold it.
        self.part(
            transform,
            Vec3::new(-0.03, -0.14, 0.03),
            Vec3::new(0.03, 0.14, 0.1),
            wood,
        );
    }

    /// Four cards around someone on fire.
    fn flames(&mut self, feet: Mat4, (half, height): (f64, f64), age: f32) {
        let layer = block_layer(Block::Fire, IVec3::X);
        let look = Look {
            front: layer,
            rest: layer,
            tint: NO_TINT,
            light: Light::FULL,
        };
        let (half, height) = (half as f32 + 0.06, height as f32);
        let top = height * (0.8 + 0.12 * (age * 11.0).sin());
        for turn in 0..4 {
            let side = Mat4::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
            let (min, max) = (
                Vec3::new(-half, 0.0, half),
                Vec3::new(half, top, half + 0.01),
            );
            self.part(feet * side, min, max, look);
        }
    }

    /// Goes up over animals in love, again and again.
    fn heart(&mut self, from: Vec3, age: f32, light: Light) {
        let white = Skin::White.layer();
        let look = Look {
            front: white,
            rest: white,
            tint: [220, 60, 64],
            light,
        };
        let up = age.fract();
        let place = from + Vec3::new((age * 3.0).sin() * 0.15, up * 0.5, 0.0);
        let transform = Mat4::from_translation(place)
            * Mat4::from_rotation_y(age)
            * Mat4::from_scale(Vec3::splat(0.045 * (1.0 - up * 0.5)));
        for (row, half) in [(1.0, 1.0), (2.0, 2.0), (3.0, 3.0)] {
            let (min, max) = (
                Vec3::new(-half, row - 3.0, -0.5),
                Vec3::new(half, row - 2.0, 0.5),
            );
            self.part(transform, min, max, look);
        }
        for x in [-3.0, 1.0] {
            let (min, max) = (Vec3::new(x, 1.0, -0.5), Vec3::new(x + 2.0, 2.0, 0.5));
            self.part(transform, min, max, look);
        }
    }

    /// Over the body of a player, a bit bigger than it.
    fn armor(
        &mut self,
        armor: &Armor,
        feet: Mat4,
        head: Mat4,
        [left_leg, right_leg, left_arm, right_arm]: [f32; 4],
        light: Light,
    ) {
        let look = |piece: Block| {
            let (material, _) = piece.armor()?;
            Some(Look {
                front: Skin::Armor.layer(),
                rest: Skin::Armor.layer(),
                // Tints are amounts of light, not colors of a screen.
                tint: ARMOR_COLORS[material]
                    .map(|part| ((part as f32 / 255.0).powf(2.2) * 255.0) as u8),
                light,
            })
        };
        let joint = |x: f32, y: f32, angle: f32| {
            feet * Mat4::from_translation(Vec3::new(x, y, 0.0)) * Mat4::from_rotation_x(angle)
        };
        let legs = [joint(-0.13, 0.72, left_leg), joint(0.13, 0.72, right_leg)];
        let mut part = |transform, min: [f32; 3], max: [f32; 3], look| {
            self.part(transform, min.into(), max.into(), look);
        };
        if let Some(look) = look(armor.helmet) {
            let neck = feet * Mat4::from_translation(Vec3::Y * 1.37) * head;
            part(neck, [-0.25, 0.27, -0.25], [0.25, 0.48, 0.25], look);
            part(neck, [-0.25, 0.04, -0.1], [0.25, 0.27, 0.25], look);
        }
        if let Some(look) = look(armor.chestplate) {
            part(feet, [-0.28, 0.76, -0.16], [0.28, 1.39, 0.16], look);
            for arm in [joint(-0.35, 1.35, left_arm), joint(0.35, 1.35, right_arm)] {
                part(arm, [-0.13, -0.28, -0.13], [0.13, 0.03, 0.13], look);
            }
        }
        if let Some(look) = look(armor.leggings) {
            part(feet, [-0.265, 0.68, -0.145], [0.265, 0.84, 0.145], look);
            for leg in legs {
                part(leg, [-0.135, -0.48, -0.135], [0.135, 0.0, 0.135], look);
            }
        }
        if let Some(look) = look(armor.boots) {
            for leg in legs {
                part(leg, [-0.15, -0.725, -0.17], [0.15, -0.46, 0.15], look);
            }
        }
    }

    /// On the back of a player.
    fn wings(&mut self, feet: Mat4, are_open: bool, look: Look) {
        let (spread, back) = if are_open { (1.25, 0.1) } else { (0.2, 0.18) };
        for side in [-1.0, 1.0] {
            let joint = feet
                * Mat4::from_translation(Vec3::new(side * 0.06, 1.36, 0.15))
                * Mat4::from_rotation_z(side * spread)
                * Mat4::from_rotation_x(-back);
            // Narrower toward the tip.
            for (top, bottom, wide) in [(0.0, -0.5, 0.36), (-0.5, -0.85, 0.27), (-0.85, -1.1, 0.14)]
            {
                let (left, right) = if side < 0.0 {
                    (-wide, 0.0)
                } else {
                    (0.0, wide)
                };
                self.part(
                    joint,
                    Vec3::new(left, bottom, 0.0),
                    Vec3::new(right, top, 0.05),
                    look,
                );
            }
        }
    }

    pub fn creature(&mut self, creature: &Creature, camera_chunk_corner: DVec3, light: Light) {
        let position = (creature.position - camera_chunk_corner).as_vec3();
        let mut feet = Mat4::from_translation(position) * Mat4::from_rotation_y(-creature.yaw);
        if let EntityKind::Animal { young, loving, .. } = creature.kind {
            if young {
                feet *= Mat4::from_scale(Vec3::splat(0.5));
            }
            if loving {
                let height = if young { 0.9 } else { 1.6 };
                self.heart(position + Vec3::Y * height, creature.age, light);
            }
        }
        let gear = creature.kind.gear();
        if gear.is_some_and(|gear| gear.young) {
            feet *= Mat4::from_scale(Vec3::splat(0.52));
        }
        if let EntityKind::WitherSkeleton {} = creature.kind {
            feet *= Mat4::from_scale(Vec3::splat(1.27));
        }
        if let EntityKind::CaveSpider {} = creature.kind {
            feet *= Mat4::from_scale(Vec3::splat(0.65));
        }
        if creature.burning {
            self.flames(feet, creature.size(), creature.age);
        }
        let tint = match creature.kind {
            _ if creature.is_hurt() => HURT_TINT,
            EntityKind::Stray { .. } => [176, 206, 222],
            EntityKind::CaveSpider {} => [120, 190, 210],
            EntityKind::Drowned { .. } => [150, 214, 226],
            _ => NO_TINT,
        };
        let is_gliding = matches!(creature.kind, EntityKind::Player { gliding: true, .. });
        let mut pitch = creature.pitch;
        if is_gliding {
            // Lying in the air, the head up to see ahead.
            let middle = Mat4::from_translation(Vec3::Y * 0.9);
            let lean = Mat4::from_rotation_x(pitch - std::f32::consts::FRAC_PI_2);
            feet *= middle * lean * middle.inverse();
            pitch = 1.1;
        }
        let look = |front: Skin, rest: Skin| Look {
            front: front.layer(),
            rest: rest.layer(),
            tint,
            light,
        };
        // Without an image.
        let plain = |color: Tint| Look {
            tint: if creature.is_hurt() { HURT_TINT } else { color },
            ..look(Skin::White, Skin::White)
        };
        // Legs and arms swing back and forth while walking.
        let step = creature.step.sin() * creature.step_size;
        let is_sitting = matches!(creature.kind, EntityKind::Player { sitting: true, .. });
        let mut legs_step = [step, -step];
        if is_sitting {
            // On the planks, legs ahead.
            feet *= Mat4::from_translation(Vec3::Y * -0.36);
            legs_step = [1.45, 1.3];
        }
        let head = Mat4::from_rotation_x(pitch);
        let hit = (creature.swing * std::f32::consts::PI).sin();
        let mut limb = |x: f32, y: f32, z: f32, angle: f32, half: f32, length: f32, look| {
            let joint = feet * Mat4::from_translation(Vec3::new(x, y, z));
            self.part(
                joint * Mat4::from_rotation_x(angle),
                Vec3::new(-half, -length, -half),
                Vec3::new(half, 0.0, half),
                look,
            );
        };
        match &creature.kind {
            EntityKind::Item { block } => {
                let turn = Mat4::from_rotation_y(creature.age);
                let height = 0.25 + (creature.age * 2.0).sin() * 0.05;
                let place = Mat4::from_translation(position + Vec3::Y * height) * turn;
                self.block(place, *block, 0.25, light);
            }
            EntityKind::Animal {
                species: Species::SnowGolem {},
                ..
            } => {
                let snow = plain([236, 241, 248]);
                let stick = plain([74, 52, 32]);
                for (size, bottom) in [(0.38, 0.0), (0.31, 0.7)] {
                    let half = Vec3::new(size, 0.0, size);
                    let top = half.with_y(bottom + size * 1.9);
                    self.part(feet, (-half).with_y(bottom), top, snow);
                }
                for side in [-1.0, 1.0] {
                    let shoulder = Vec3::new(side * 0.3, 1.1, 0.0);
                    let arm = feet
                        * Mat4::from_translation(shoulder)
                        * Mat4::from_rotation_x(hit * 1.4)
                        * Mat4::from_rotation_z(side * 0.35);
                    let (from, to) = (side.min(0.0) * 0.5, side.max(0.0) * 0.5);
                    self.part(
                        arm,
                        Vec3::new(from, -0.04, -0.04),
                        Vec3::new(to, 0.04, 0.04),
                        stick,
                    );
                }
                let carved = Block::CarvedPumpkin;
                let pumpkin = Look {
                    front: block_layer(carved, carved.facing()),
                    rest: block_layer(carved, -carved.facing()),
                    ..look(Skin::White, Skin::White)
                };
                let neck = feet * Mat4::from_translation(Vec3::Y * 1.29) * head;
                let half = Vec3::new(0.29, 0.0, 0.29);
                self.part(neck, -half, half.with_y(0.58), pumpkin);
            }
            EntityKind::Animal {
                species: Species::Golem {},
                ..
            } => {
                let hide = look(Skin::GolemHide, Skin::GolemHide);
                limb(-0.24, 1.0, 0.0, step * 0.7, 0.17, 1.0, hide);
                limb(0.24, 1.0, 0.0, step * -0.7, 0.17, 1.0, hide);
                // Long arms, both up when it hits.
                limb(-0.74, 2.1, 0.0, step * -0.5 + hit * 2.2, 0.15, 1.6, hide);
                limb(0.74, 2.1, 0.0, step * 0.5 + hit * 2.2, 0.15, 1.6, hide);
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(feet, min.into(), max.into(), look);
                };
                part([-0.36, 1.0, -0.2], [0.36, 1.35, 0.2], hide);
                part([-0.6, 1.35, -0.32], [0.6, 2.15, 0.32], hide);
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, 2.1, -0.16)) * head;
                self.part(
                    neck,
                    Vec3::new(-0.25, 0.0, -0.25),
                    Vec3::new(0.25, 0.6, 0.25),
                    look(Skin::GolemFace, Skin::GolemHide),
                );
                self.part(
                    neck,
                    Vec3::new(-0.06, 0.04, -0.37),
                    Vec3::new(0.06, 0.28, -0.25),
                    hide,
                );
            }
            EntityKind::Animal {
                species: Species::Villager { job },
                ..
            } => {
                let robe = Look {
                    tint: match (creature.is_hurt(), job) {
                        (true, _) => HURT_TINT,
                        (_, 0) => [150, 104, 58],
                        (_, 1) => [62, 62, 68],
                        (_, 2) => [196, 184, 176],
                        (_, 3) => [70, 104, 56],
                        (_, 5) => [226, 222, 210],
                        _ => [116, 56, 138],
                    },
                    ..look(Skin::Robe, Skin::Robe)
                };
                limb(
                    -0.1,
                    0.7,
                    0.0,
                    step * 0.7,
                    0.1,
                    0.7,
                    look(Skin::Trousers, Skin::Trousers),
                );
                limb(
                    0.1,
                    0.7,
                    0.0,
                    step * -0.7,
                    0.1,
                    0.7,
                    look(Skin::Trousers, Skin::Trousers),
                );
                self.part(
                    feet,
                    Vec3::new(-0.26, 0.35, -0.17),
                    Vec3::new(0.26, 1.42, 0.17),
                    robe,
                );
                // Their arms are always crossed.
                let arms = feet
                    * Mat4::from_translation(Vec3::new(0.0, 1.1, -0.2))
                    * Mat4::from_rotation_x(0.7);
                self.part(
                    arms,
                    Vec3::new(-0.4, -0.12, -0.14),
                    Vec3::new(0.4, 0.12, 0.14),
                    robe,
                );
                let neck = feet * Mat4::from_translation(Vec3::Y * 1.42) * head;
                let face = look(Skin::VillagerFace, Skin::VillagerHead);
                self.part(
                    neck,
                    Vec3::new(-0.23, 0.0, -0.23),
                    Vec3::new(0.23, 0.56, 0.23),
                    face,
                );
                self.part(
                    neck,
                    Vec3::new(-0.06, 0.04, -0.33),
                    Vec3::new(0.06, 0.26, -0.23),
                    look(Skin::VillagerHead, Skin::VillagerHead),
                );
            }
            EntityKind::Animal {
                species: Species::Cow {},
                ..
            } => {
                let hide = look(Skin::CowHide, Skin::CowHide);
                for (x, z) in [(-0.2, -0.35), (0.2, -0.35), (-0.2, 0.4), (0.2, 0.4)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.7, z, angle, 0.12, 0.7, hide);
                }
                self.part(
                    feet,
                    Vec3::new(-0.35, 0.65, -0.55),
                    Vec3::new(0.35, 1.3, 0.55),
                    hide,
                );
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, 1.2, -0.5)) * head;
                self.part(
                    neck,
                    Vec3::new(-0.23, -0.2, -0.36),
                    Vec3::new(0.23, 0.28, 0.05),
                    look(Skin::CowFace, Skin::CowHide),
                );
                let horn = plain([222, 214, 198]);
                for x in [-0.28, 0.22] {
                    self.part(
                        neck,
                        Vec3::new(x, 0.16, -0.2),
                        Vec3::new(x + 0.06, 0.38, -0.12),
                        horn,
                    );
                }
            }
            EntityKind::Animal {
                species: Species::Fish { coat },
                ..
            } => {
                const COATS: [Tint; 5] = [
                    [150, 162, 158],
                    [196, 112, 92],
                    [236, 150, 66],
                    [234, 206, 104],
                    [116, 124, 196],
                ];
                let color = COATS[*coat as usize % COATS.len()];
                let (scales, fins) = (plain(color), plain(color.map(|c| c / 4 * 3)));
                let wag = (creature.age * 9.0).sin() * 0.45;
                let tail = feet
                    * Mat4::from_translation(Vec3::new(0.0, 0.15, 0.13))
                    * Mat4::from_rotation_y(wag);
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                bit(feet, [-0.05, 0.05, -0.22], [0.05, 0.26, 0.14], scales);
                bit(feet, [-0.04, 0.09, -0.3], [0.04, 0.22, -0.22], scales);
                bit(feet, [-0.01, 0.26, -0.12], [0.01, 0.33, 0.08], fins);
                bit(tail, [-0.01, -0.1, 0.0], [0.01, 0.11, 0.16], fins);
                for side in [-1.0f32, 1.0] {
                    let eye = Vec3::new(side * 0.045, 0.18, -0.26);
                    let half = Vec3::new(0.008, 0.02, 0.02);
                    self.part(feet, eye - half, eye + half, plain([24, 24, 30]));
                }
            }
            EntityKind::Animal {
                species: Species::Squid {},
                ..
            } => {
                let hide = plain([84, 104, 134]);
                for i in 0..8 {
                    let angle = i as f32 * std::f32::consts::FRAC_PI_4;
                    // Together, as if it pushed the water.
                    let open = 0.25 + (creature.age * 2.2).sin() * 0.3;
                    let arm = feet
                        * Mat4::from_rotation_y(angle)
                        * Mat4::from_translation(Vec3::new(0.0, 0.42, -0.2))
                        * Mat4::from_rotation_x(open);
                    let (min, max) = (Vec3::new(-0.04, -0.6, -0.04), Vec3::new(0.04, 0.0, 0.04));
                    self.part(arm, min, max, hide);
                }
                let half = Vec3::new(0.27, 0.0, 0.27);
                self.part(feet, (-half).with_y(0.4), half.with_y(1.0), hide);
                for side in [-1.0f32, 1.0] {
                    for (size, out, color) in [(0.07, 0.275, [232; 3]), (0.035, 0.28, [20; 3])] {
                        let eye = Vec3::new(side * 0.13, 0.55, -out);
                        let half = Vec3::new(size, size, 0.004);
                        self.part(feet, eye - half, eye + half, plain(color));
                    }
                }
            }
            EntityKind::Animal {
                species: Species::Pig {},
                ..
            } => {
                let hide = look(Skin::PigHide, Skin::PigHide);
                for (x, z) in [(-0.17, -0.3), (0.17, -0.3), (-0.17, 0.35), (0.17, 0.35)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.38, z, angle, 0.12, 0.38, hide);
                }
                self.part(
                    feet,
                    Vec3::new(-0.3, 0.33, -0.48),
                    Vec3::new(0.3, 0.85, 0.5),
                    hide,
                );
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, 0.75, -0.42)) * head;
                self.part(
                    neck,
                    Vec3::new(-0.24, -0.22, -0.42),
                    Vec3::new(0.24, 0.26, 0.05),
                    look(Skin::PigFace, Skin::PigHide),
                );
                self.part(
                    neck,
                    Vec3::new(-0.12, -0.14, -0.48),
                    Vec3::new(0.12, 0.02, -0.42),
                    look(Skin::PigHide, Skin::PigHide),
                );
            }
            EntityKind::Animal {
                species:
                    Species::Wolf {
                        tame,
                        sitting,
                        angry,
                        collar,
                        health,
                    },
                ..
            } => {
                let hide = look(Skin::WolfHide, Skin::WolfHide);
                let face = if *angry {
                    Skin::AngryWolfFace
                } else {
                    Skin::WolfFace
                };
                for (x, z) in [(-0.12, -0.28), (0.12, -0.28), (-0.12, 0.3), (0.12, 0.3)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    match (sitting, z > 0.0) {
                        (true, true) => limb(x, 0.08, 0.34, 1.5, 0.075, 0.4, hide),
                        _ => limb(x, 0.46, z, angle, 0.07, 0.46, hide),
                    }
                }
                // Sits on the back of it, the chest up.
                let lean = if *sitting { 0.62 } else { 0.0 };
                let hips = Vec3::new(0.0, if *sitting { 0.2 } else { 0.56 }, 0.36);
                let body = feet * Mat4::from_translation(hips) * Mat4::from_rotation_x(lean);
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                bit(body, [-0.17, -0.15, -0.5], [0.17, 0.17, 0.04], hide);
                bit(body, [-0.22, -0.18, -0.82], [0.22, 0.22, -0.44], hide);
                // Low when it is hurt.
                let droop = if *tame {
                    *health as f32 / 20.0 * 1.3
                } else {
                    0.5
                };
                let tail = body
                    * Mat4::from_translation(Vec3::new(0.0, 0.1, 0.02))
                    * Mat4::from_rotation_x(-0.35 - droop);
                bit(tail, [-0.05, -0.45, -0.05], [0.05, 0.0, 0.05], hide);
                let height = if *sitting { 0.86 } else { 0.68 };
                let front = if *sitting { -0.32 } else { -0.44 };
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, height, front)) * head;
                let front = look(face, Skin::WolfHide);
                bit(neck, [-0.17, -0.12, -0.3], [0.17, 0.2, 0.02], front);
                bit(neck, [-0.08, -0.11, -0.52], [0.08, 0.03, -0.3], hide);
                bit(
                    neck,
                    [-0.035, -0.01, -0.535],
                    [0.035, 0.04, -0.47],
                    plain([40; 3]),
                );
                for x in [-0.15, 0.05] {
                    bit(neck, [x, 0.2, -0.12], [x + 0.1, 0.33, -0.06], hide);
                }
                if let Some(color) = COLORS.get(*collar as usize).filter(|_| *tame) {
                    let layer = block_layer(color.wool, IVec3::Y);
                    let band = Look {
                        front: layer,
                        rest: layer,
                        tint,
                        light,
                    };
                    bit(body, [-0.24, -0.2, -0.76], [0.24, 0.24, -0.66], band);
                }
            }
            EntityKind::Animal {
                species:
                    Species::Cat {
                        coat,
                        tame,
                        sitting,
                        collar,
                    },
                ..
            } => {
                // The paws, the mouth and the end of the tail are of another color.
                let (color, ends, eyes) = [
                    ([150, 122, 92], [226, 214, 196], [126, 160, 74]),
                    ([52, 48, 56], [52, 48, 56], [206, 178, 74]),
                    ([252, 250, 246], [240, 232, 224], [104, 152, 190]),
                    ([222, 152, 86], [250, 240, 226], [140, 158, 70]),
                    ([140, 144, 154], [228, 228, 230], [196, 160, 70]),
                    ([240, 224, 200], [98, 76, 66], [104, 152, 190]),
                ][*coat as usize % 6];
                let painted = |color: Tint| Look {
                    tint: if creature.is_hurt() { HURT_TINT } else { color },
                    ..look(Skin::WolfHide, Skin::WolfHide)
                };
                let (hide, ends) = (painted(color), painted(ends));
                for (x, z) in [(-0.07, -0.18), (0.07, -0.18), (-0.07, 0.2), (0.07, 0.2)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    match (sitting, z > 0.0) {
                        (true, true) => limb(x * 1.3, 0.05, 0.2, 1.5, 0.045, 0.24, ends),
                        _ => limb(x, 0.26, z, angle, 0.045, 0.26, ends),
                    }
                }
                let lean = if *sitting { 0.75 } else { 0.0 };
                let hips = Vec3::new(0.0, if *sitting { 0.12 } else { 0.32 }, 0.24);
                let body = feet * Mat4::from_translation(hips) * Mat4::from_rotation_x(lean);
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                bit(body, [-0.12, -0.09, -0.5], [0.12, 0.12, 0.03], hide);
                // Up when it stands, around it when it sits.
                let raised = if *sitting { 0.7 } else { 2.3 };
                let sway = (creature.age * 1.7).sin() * 0.15;
                let tail = body
                    * Mat4::from_translation(Vec3::new(0.0, 0.06, 0.0))
                    * Mat4::from_rotation_z(sway)
                    * Mat4::from_rotation_x(-raised);
                bit(tail, [-0.03, -0.26, -0.03], [0.03, 0.0, 0.03], hide);
                bit(tail, [-0.03, -0.4, -0.03], [0.03, -0.26, 0.03], ends);
                let (height, front) = if *sitting {
                    (0.5, -0.14)
                } else {
                    (0.42, -0.27)
                };
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, height, front)) * head;
                bit(neck, [-0.13, -0.08, -0.22], [0.13, 0.13, 0.02], hide);
                bit(neck, [-0.07, -0.08, -0.27], [0.07, 0.0, -0.22], ends);
                let nose = plain([196, 128, 124]);
                bit(neck, [-0.02, -0.025, -0.28], [0.02, 0.005, -0.27], nose);
                for x in [-0.1, 0.04] {
                    bit(
                        neck,
                        [x, 0.02, -0.225],
                        [x + 0.06, 0.07, -0.21],
                        plain(eyes),
                    );
                    let pupil = plain([30, 28, 32]);
                    bit(
                        neck,
                        [x + 0.02, 0.02, -0.23],
                        [x + 0.04, 0.07, -0.21],
                        pupil,
                    );
                    bit(neck, [x, 0.13, -0.1], [x + 0.06, 0.2, -0.05], hide);
                }
                if let Some(color) = COLORS.get(*collar as usize).filter(|_| *tame) {
                    let layer = block_layer(color.wool, IVec3::Y);
                    let band = Look {
                        front: layer,
                        rest: layer,
                        tint,
                        light,
                    };
                    bit(body, [-0.13, -0.1, -0.47], [0.13, 0.13, -0.42], band);
                }
            }
            EntityKind::Animal {
                species: Species::PolarBear { angry },
                ..
            } => {
                let (hide, muzzle) = (plain([238, 238, 234]), plain([222, 216, 204]));
                let dark = plain([34, 32, 36]);
                for (x, z) in [(-0.26, -0.5), (0.26, -0.5), (-0.26, 0.5), (0.26, 0.5)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.65, z, angle * 0.7, 0.15, 0.65, hide);
                }
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                bit(feet, [-0.44, 0.55, -0.2], [0.44, 1.28, 0.75], hide);
                bit(feet, [-0.36, 0.6, -0.7], [0.36, 1.2, -0.2], hide);
                bit(feet, [-0.07, 0.95, 0.75], [0.07, 1.12, 0.84], hide);
                // Low when it is about to bite.
                let height = if *angry { 0.86 } else { 1.02 };
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, height, -0.68)) * head;
                bit(neck, [-0.23, -0.18, -0.4], [0.23, 0.22, 0.04], hide);
                bit(neck, [-0.13, -0.17, -0.62], [0.13, 0.04, -0.4], muzzle);
                bit(neck, [-0.06, -0.01, -0.64], [0.06, 0.05, -0.56], dark);
                for x in [-0.15, 0.09] {
                    bit(neck, [x, 0.04, -0.41], [x + 0.06, 0.1, -0.39], dark);
                }
                for x in [-0.23, 0.11] {
                    bit(neck, [x, 0.2, -0.14], [x + 0.12, 0.3, -0.06], hide);
                }
            }
            EntityKind::Animal {
                species: Species::Fox { white },
                ..
            } => {
                let painted = |color: Tint| Look {
                    tint: if creature.is_hurt() { HURT_TINT } else { color },
                    ..look(Skin::WolfHide, Skin::WolfHide)
                };
                // The fur, the chest with the end of the tail, and the paws.
                let (fur, ends, paws): (Tint, Tint, Tint) = match white {
                    true => ([232, 236, 242], [246; 3], [196, 200, 212]),
                    false => ([232, 142, 74], [252, 246, 236], [84, 62, 56]),
                };
                let fur = if *white { plain(fur) } else { painted(fur) };
                let (ends, paws) = (plain(ends), plain(paws));
                for (x, z) in [(-0.09, -0.2), (0.09, -0.2), (-0.09, 0.2), (0.09, 0.2)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.28, z, angle, 0.05, 0.28, paws);
                }
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                bit(feet, [-0.15, 0.24, -0.3], [0.15, 0.52, 0.3], fur);
                let sway = (creature.age * 1.9).sin() * 0.12;
                let tail = feet
                    * Mat4::from_translation(Vec3::new(0.0, 0.42, 0.28))
                    * Mat4::from_rotation_y(sway)
                    * Mat4::from_rotation_x(0.3);
                bit(tail, [-0.1, -0.1, 0.0], [0.1, 0.1, 0.34], fur);
                bit(tail, [-0.09, -0.09, 0.34], [0.09, 0.09, 0.48], ends);
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, 0.5, -0.28)) * head;
                bit(neck, [-0.19, -0.12, -0.28], [0.19, 0.18, 0.04], fur);
                bit(neck, [-0.09, -0.12, -0.44], [0.09, 0.0, -0.28], ends);
                let dark = plain([36, 30, 34]);
                bit(neck, [-0.03, -0.03, -0.46], [0.03, 0.01, -0.43], dark);
                for x in [-0.15, 0.09] {
                    bit(neck, [x, 0.02, -0.29], [x + 0.06, 0.07, -0.27], dark);
                }
                for x in [-0.18, 0.07] {
                    bit(neck, [x, 0.18, -0.12], [x + 0.11, 0.32, -0.06], fur);
                    bit(
                        neck,
                        [x + 0.02, 0.26, -0.125],
                        [x + 0.09, 0.33, -0.055],
                        paws,
                    );
                }
            }
            EntityKind::Animal {
                species: Species::Bee { angry, pollen },
                ..
            } => {
                let (fur, dark) = (plain([244, 190, 74]), plain([84, 58, 50]));
                let middle = feet * Mat4::from_translation(Vec3::Y * 0.25);
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                // Stripes, from the face to the sting.
                for (i, look) in [fur, dark, fur, dark, fur].into_iter().enumerate() {
                    let z = -0.3 + i as f32 * 0.12;
                    bit(middle, [-0.19, -0.17, z], [0.19, 0.19, z + 0.12], look);
                }
                bit(middle, [-0.02, -0.03, 0.3], [0.02, 0.01, 0.38], dark);
                let eyes = match angry {
                    true => plain([206, 62, 54]),
                    false => plain([70, 92, 128]),
                };
                for side in [-1.0f32, 1.0] {
                    let (near, far) = (0.09 * side, 0.195 * side);
                    let (low, high) = (near.min(far), near.max(far));
                    bit(middle, [low, -0.03, -0.31], [high, 0.09, -0.22], eyes);
                    let feeler = side * 0.08;
                    bit(
                        middle,
                        [feeler - 0.015, 0.15, -0.42],
                        [feeler + 0.015, 0.18, -0.28],
                        dark,
                    );
                    for z in [-0.14, 0.0, 0.14] {
                        let leg = side * 0.1;
                        let look = if *pollen && z == 0.0 { fur } else { dark };
                        bit(
                            middle,
                            [leg - 0.02, -0.25, z - 0.02],
                            [leg + 0.02, -0.17, z + 0.02],
                            look,
                        );
                    }
                    let beat = (creature.age * 45.0).sin() * 0.45 + 0.25;
                    let wing = middle
                        * Mat4::from_translation(Vec3::new(side * 0.06, 0.2, -0.05))
                        * Mat4::from_rotation_z(side * beat);
                    let (start, end) = ((0.36 * side).min(0.0), (0.36 * side).max(0.0));
                    let veil = plain([222, 234, 244]);
                    bit(wing, [start, 0.0, -0.1], [end, 0.012, 0.16], veil);
                }
                if *pollen {
                    let dust = plain([255, 226, 128]);
                    for (x, z) in [(-0.21, 0.02), (0.19, 0.08), (-0.21, 0.2), (0.19, -0.1)] {
                        bit(middle, [x, -0.1, z], [x + 0.02, -0.03, z + 0.07], dust);
                    }
                }
            }
            EntityKind::Animal {
                species:
                    Species::Horse {
                        coat,
                        saddled,
                        armor,
                    },
                ..
            } => {
                // The mane is darker, but for the last one.
                let (color, mane) = [
                    ([150, 98, 62], [54, 38, 30]),
                    ([92, 62, 44], [40, 30, 26]),
                    ([206, 166, 108], [238, 226, 200]),
                    ([72, 68, 70], [40, 38, 42]),
                    ([252, 250, 246], [206, 202, 198]),
                ][*coat as usize % 5];
                let painted = |color: Tint| Look {
                    tint: if creature.is_hurt() { HURT_TINT } else { color },
                    ..look(Skin::WolfHide, Skin::WolfHide)
                };
                let (hide, mane) = (painted(color), painted(mane));
                for (x, z) in [(-0.18, -0.5), (0.18, -0.5), (-0.18, 0.52), (0.18, 0.52)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.95, z, angle * 0.8, 0.09, 0.95, hide);
                }
                let mut bit = |place, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                bit(feet, [-0.29, 0.85, -0.68], [0.29, 1.4, 0.68], hide);
                let tail = feet
                    * Mat4::from_translation(Vec3::new(0.0, 1.34, 0.66))
                    * Mat4::from_rotation_x(-0.4);
                bit(tail, [-0.07, -0.75, -0.06], [0.07, 0.0, 0.07], mane);
                let neck = feet
                    * Mat4::from_translation(Vec3::new(0.0, 1.2, -0.56))
                    * Mat4::from_rotation_x(-0.5);
                bit(neck, [-0.11, -0.05, -0.2], [0.11, 0.72, 0.14], hide);
                bit(neck, [-0.04, 0.05, 0.14], [0.04, 0.86, 0.22], mane);
                let top = neck
                    * Mat4::from_translation(Vec3::new(0.0, 0.66, 0.0))
                    * Mat4::from_rotation_x(0.2)
                    * head;
                bit(top, [-0.14, -0.08, -0.24], [0.14, 0.24, 0.16], hide);
                bit(top, [-0.1, -0.08, -0.56], [0.1, 0.14, -0.24], hide);
                bit(top, [-0.05, 0.14, -0.26], [0.05, 0.27, 0.18], mane);
                for x in [-0.13, 0.05] {
                    bit(top, [x, 0.24, 0.04], [x + 0.08, 0.4, 0.09], hide);
                }
                let dark = plain([28, 24, 24]);
                for x in [-0.15, 0.13] {
                    bit(top, [x, 0.08, -0.2], [x + 0.02, 0.15, -0.12], dark);
                }
                for x in [-0.07, 0.03] {
                    bit(top, [x, 0.02, -0.57], [x + 0.04, 0.06, -0.55], dark);
                }
                if let Some((metal, _)) = armor.horse_armor() {
                    let color = [[204, 206, 212], [240, 206, 98], [132, 210, 208]][metal];
                    let (plate, edge) = (plain(color), plain(color.map(|c| c / 4 * 3)));
                    bit(feet, [-0.31, 0.98, -0.7], [0.31, 1.42, -0.24], plate);
                    bit(feet, [-0.31, 0.98, 0.28], [0.31, 1.42, 0.7], plate);
                    bit(feet, [-0.32, 0.92, -0.71], [0.32, 0.98, -0.24], edge);
                    bit(feet, [-0.32, 0.92, 0.28], [0.32, 0.98, 0.71], edge);
                    bit(neck, [-0.125, 0.1, -0.215], [0.125, 0.6, 0.0], plate);
                    bit(top, [-0.11, 0.05, -0.5], [0.11, 0.155, -0.24], plate);
                    bit(top, [-0.15, 0.17, -0.25], [0.15, 0.255, 0.0], plate);
                }
                if *saddled {
                    let (leather, iron) = (plain([122, 74, 44]), plain([168, 170, 176]));
                    bit(feet, [-0.31, 1.1, -0.2], [0.31, 1.44, 0.26], leather);
                    bit(feet, [-0.2, 1.44, 0.16], [0.2, 1.54, 0.26], leather);
                    bit(feet, [-0.06, 1.44, -0.2], [0.06, 1.54, -0.13], leather);
                    for x in [-0.34, 0.31] {
                        bit(feet, [x, 0.72, -0.04], [x + 0.03, 1.1, 0.03], leather);
                        bit(feet, [x - 0.02, 0.66, -0.08], [x + 0.05, 0.72, 0.07], iron);
                    }
                    bit(top, [-0.11, -0.03, -0.42], [0.11, 0.02, -0.37], leather);
                }
            }
            EntityKind::Animal {
                species: Species::Chicken {},
                ..
            } => {
                let (white, yellow) = (plain([240, 240, 236]), plain([226, 170, 70]));
                for (x, angle) in [(-0.09, step), (0.09, -step)] {
                    limb(x, 0.28, 0.03, angle, 0.03, 0.28, yellow);
                }
                self.part(
                    feet,
                    Vec3::new(-0.17, 0.26, -0.22),
                    Vec3::new(0.17, 0.6, 0.24),
                    white,
                );
                for x in [-0.22, 0.17] {
                    self.part(
                        feet,
                        Vec3::new(x, 0.32, -0.14),
                        Vec3::new(x + 0.05, 0.56, 0.18),
                        white,
                    );
                }
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, 0.55, -0.2)) * head;
                let mut bit = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(neck, min.into(), max.into(), look);
                };
                bit([-0.11, 0.0, -0.12], [0.11, 0.33, 0.06], white);
                bit([-0.1, 0.13, -0.24], [0.1, 0.21, -0.12], yellow);
                bit(
                    [-0.05, 0.02, -0.18],
                    [0.05, 0.13, -0.12],
                    plain([196, 62, 54]),
                );
                for x in [-0.12, 0.09] {
                    bit([x, 0.21, -0.1], [x + 0.03, 0.27, -0.05], plain([24; 3]));
                }
            }
            EntityKind::Animal {
                species: Species::Sheep { color },
                shorn,
                ..
            } => {
                let skin = look(Skin::ShornSheep, Skin::ShornSheep);
                for (x, z) in [(-0.16, -0.3), (0.16, -0.3), (-0.16, 0.3), (0.16, 0.3)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.55, z, angle, 0.09, 0.55, skin);
                }
                let wool = COLORS
                    .get(*color as usize)
                    .map_or(0, |color| block_layer(color.wool, IVec3::Y));
                let (coat, thick) = if *shorn {
                    (skin, 0.0)
                } else {
                    let look = Look {
                        front: wool,
                        rest: wool,
                        tint,
                        light,
                    };
                    (look, 0.09)
                };
                let body = Vec3::new(0.25, 0.45, 0.42) + thick;
                self.part(
                    feet,
                    Vec3::new(-body.x, 0.55 - thick * 0.5, -body.z),
                    Vec3::new(body.x, 0.5 + body.y, body.z),
                    coat,
                );
                let neck = feet * Mat4::from_translation(Vec3::new(0.0, 1.0, -0.42)) * head;
                self.part(
                    neck,
                    Vec3::new(-0.16, -0.13, -0.38),
                    Vec3::new(0.16, 0.23, 0.05),
                    look(Skin::SheepFace, Skin::ShornSheep),
                );
                if !*shorn {
                    self.part(
                        neck,
                        Vec3::new(-0.2, -0.16, -0.24),
                        Vec3::new(0.2, 0.28, 0.08),
                        coat,
                    );
                }
            }
            EntityKind::Creeper { swelling, charged } => {
                let skin = Skin::CreeperBody;
                // Lightning still runs over it.
                let look = |front, rest| match creature.is_hurt() || !charged {
                    true => look(front, rest),
                    false => Look {
                        tint: CHARGED_TINT,
                        light: Light::FULL,
                        ..look(front, rest)
                    },
                };
                for (x, z) in [(-0.12, -0.2), (0.12, -0.2), (-0.12, 0.2), (0.12, 0.2)] {
                    let angle = if x * z > 0.0 { step } else { -step };
                    limb(x, 0.35, z, angle, 0.12, 0.35, look(skin, skin));
                }
                let pulse = if *swelling {
                    (creature.age * 14.0).sin() * 0.08 + 1.12
                } else {
                    1.0
                };
                let body = feet * Mat4::from_scale(Vec3::new(pulse, 1.0, pulse));
                self.part(
                    body,
                    Vec3::new(-0.24, 0.35, -0.14),
                    Vec3::new(0.24, 1.1, 0.14),
                    look(skin, skin),
                );
                self.part(
                    body * Mat4::from_translation(Vec3::Y * 1.1) * head,
                    Vec3::new(-0.25, 0.0, -0.25),
                    Vec3::new(0.25, 0.5, 0.25),
                    look(Skin::CreeperFace, skin),
                );
            }
            EntityKind::Block { block } => {
                let place = Mat4::from_translation(position + Vec3::Y * 0.5);
                // White flashes for TNT.
                let light = if creature.is_hurt() {
                    Light::FULL
                } else {
                    light
                };
                self.block(place, *block, 0.99, light);
            }
            EntityKind::Dragon {} => {
                let hide = look(Skin::DragonHide, Skin::DragonHide);
                let wing = look(Skin::DragonWing, Skin::DragonWing);
                let bone = look(Skin::DragonFin, Skin::DragonFin);
                let age = creature.age;
                let body = feet * Mat4::from_translation(Vec3::Y * 1.6) * head;
                let at = |x: f32, y: f32, z: f32| body * Mat4::from_translation(Vec3::new(x, y, z));
                let mut cube = |place: Mat4, half: [f32; 3], look| {
                    self.part(place, -Vec3::from(half), half.into(), look);
                };
                cube(at(0.0, 0.0, 0.4), [1.3, 1.1, 2.6], hide);
                for i in 0..3 {
                    cube(at(0.0, 1.35, i as f32 * 1.6 - 1.2), [0.12, 0.35, 0.5], bone);
                }
                // The neck and the tail bend like snakes.
                let sway = |i: f32| (age * 1.7 - i * 0.5).sin();
                for i in 0..5 {
                    let far = i as f32;
                    let place = at(sway(far) * 0.06 * far, 0.3 + far * 0.16, -2.4 - far * 0.85);
                    cube(place, [0.5, 0.5, 0.46], hide);
                    cube(
                        place * Mat4::from_translation(Vec3::Y * 0.65),
                        [0.08, 0.2, 0.25],
                        bone,
                    );
                }
                for i in 0..10 {
                    let far = i as f32;
                    let place = at(
                        sway(far) * 0.11 * far,
                        0.2 + sway(far + 2.0) * 0.05 * far,
                        3.4 + far * 0.85,
                    );
                    let half = 0.55 - far * 0.035;
                    cube(place, [half, half, 0.46], hide);
                    cube(
                        place * Mat4::from_translation(Vec3::Y * (half + 0.15)),
                        [0.08, 0.2, 0.25],
                        bone,
                    );
                }
                let skull = at(sway(5.0) * 0.3, 1.2, -6.9);
                let on =
                    |x: f32, y: f32, z: f32| skull * Mat4::from_translation(Vec3::new(x, y, z));
                cube(
                    skull,
                    [0.8, 0.65, 0.8],
                    look(Skin::DragonFace, Skin::DragonHide),
                );
                cube(on(0.0, -0.15, -1.4), [0.55, 0.25, 0.7], hide);
                let jaw = 0.18 + 0.12 * (age * 2.3).sin();
                let jaw = on(0.0, -0.45, -0.7) * Mat4::from_rotation_x(-jaw);
                cube(
                    jaw * Mat4::from_translation(Vec3::Z * -0.7),
                    [0.5, 0.12, 0.7],
                    hide,
                );
                for side in [-1.0, 1.0] {
                    cube(on(side * 0.5, 0.85, 0.4), [0.1, 0.25, 0.3], bone);
                    cube(on(side * 0.3, 0.2, -1.9), [0.1, 0.12, 0.15], bone);
                    let flap = (age * 4.2).sin() * 0.55 + 0.12;
                    let fold = (age * 4.2 - 1.1).sin() * 0.6 - 0.1;
                    let shoulder = at(side * 1.2, 0.8, -1.4) * Mat4::from_rotation_z(side * flap);
                    let elbow = shoulder
                        * Mat4::from_translation(Vec3::X * side * 5.0)
                        * Mat4::from_rotation_z(side * fold);
                    for (joint, deep) in [(shoulder, 2.2), (elbow, 1.8)] {
                        let half = joint * Mat4::from_translation(Vec3::X * side * 2.5);
                        cube(half, [2.5, 0.2, 0.22], bone);
                        let skin = half * Mat4::from_translation(Vec3::Z * deep);
                        cube(skin, [2.5, 0.05, deep], wing);
                    }
                    for (z, long) in [(-1.3, 0.8), (2.2, 1.0)] {
                        let hip = at(side * 1.1, -0.7, z) * Mat4::from_rotation_x(0.5);
                        let leg = hip * Mat4::from_translation(Vec3::Y * -long * 0.7);
                        cube(leg, [0.35, long * 0.7, 0.35], hide);
                        let foot = hip * Mat4::from_translation(Vec3::new(0.0, -long * 1.4, -0.3));
                        cube(foot, [0.4, 0.15, 0.6], hide);
                    }
                }
            }
            EntityKind::Orb {} => {
                let glow = 0.75 + 0.25 * (creature.age * 5.0).sin();
                let look = Look {
                    tint: [(150.0 * glow) as u8, 250, 40],
                    light: Light::FULL,
                    ..look(Skin::White, Skin::White)
                };
                let spin = Mat4::from_rotation_y(creature.age * 3.0) * Mat4::from_rotation_x(0.8);
                let place = Mat4::from_translation(position + Vec3::Y * 0.12);
                self.part(place * spin, Vec3::splat(-0.07), Vec3::splat(0.07), look);
            }
            // The knot, on a fence.
            EntityKind::Lead { holder: 0, .. } => {
                let (min, max) = (Vec3::new(-0.16, 0.5, -0.16), Vec3::new(0.16, 0.7, 0.16));
                self.part(feet, min, max, plain([124, 88, 58]));
            }
            EntityKind::Lead { .. } => {}
            EntityKind::Bobber { .. } => {
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(feet, min.into(), max.into(), look);
                };
                part(
                    [-0.09, 0.0, -0.09],
                    [0.09, 0.1, 0.09],
                    plain([214, 208, 198]),
                );
                part(
                    [-0.09, 0.1, -0.09],
                    [0.09, 0.19, 0.09],
                    plain([186, 44, 40]),
                );
                part(
                    [-0.015, 0.19, -0.015],
                    [0.015, 0.27, 0.015],
                    plain([60, 48, 40]),
                );
            }
            EntityKind::Minecart {} | EntityKind::ChestMinecart {} => {
                let place = feet * Mat4::from_rotation_x(pitch);
                let (iron, dark) = (plain([140, 142, 148]), plain([84, 86, 92]));
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                part([-0.4, 0.1, -0.55], [0.4, 0.2, 0.55], dark);
                part([-0.48, 0.1, -0.62], [-0.4, 0.7, 0.62], iron);
                part([0.4, 0.1, -0.62], [0.48, 0.7, 0.62], iron);
                part([-0.4, 0.1, -0.62], [0.4, 0.7, -0.54], iron);
                part([-0.4, 0.1, 0.54], [0.4, 0.7, 0.62], iron);
                for (x, z) in [(-0.36, -0.4), (0.3, -0.4), (-0.36, 0.28), (0.3, 0.28)] {
                    part([x, 0.0, z], [x + 0.06, 0.12, z + 0.12], dark);
                }
                if matches!(creature.kind, EntityKind::ChestMinecart {}) {
                    let chest = place * Mat4::from_translation(Vec3::Y * 0.6);
                    self.block(chest, Block::Chest, 0.78, light);
                }
            }
            EntityKind::Frame { held, turn } => {
                let planks = block_layer(Block::Planks, IVec3::Y);
                let wood = Look {
                    front: planks,
                    rest: planks,
                    tint: [214, 190, 160],
                    light,
                };
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(feet, min.into(), max.into(), look);
                };
                part(
                    [-0.31, 0.065, 0.02],
                    [0.31, 0.685, 0.055],
                    plain([120, 72, 44]),
                );
                part([-0.375, 0.0, -0.02], [0.375, 0.065, 0.058], wood);
                part([-0.375, 0.685, -0.02], [0.375, 0.75, 0.058], wood);
                part([-0.375, 0.065, -0.02], [-0.31, 0.685, 0.058], wood);
                part([0.31, 0.065, -0.02], [0.375, 0.685, 0.058], wood);
                if *held != Block::Air {
                    let middle = feet
                        * Mat4::from_translation(Vec3::new(0.0, 0.375, -0.02))
                        // Seen from the front, as in pockets.
                        * Mat4::from_rotation_y(std::f32::consts::PI)
                        * Mat4::from_rotation_z(*turn as f32 * -std::f32::consts::FRAC_PI_4);
                    self.block(
                        middle,
                        *held,
                        if held.is_flat() { 0.5 } else { 0.28 },
                        light,
                    );
                }
            }
            EntityKind::ArmorStand { held, armor } => {
                let layer = |block| block_layer(block, IVec3::Y);
                let look = |layer| Look {
                    front: layer,
                    rest: layer,
                    tint: NO_TINT,
                    light,
                };
                let (wood, stone) = (look(layer(Block::Planks)), look(layer(Block::Stone)));
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(feet, min.into(), max.into(), look);
                };
                part([-0.375, 0.0, -0.375], [0.375, 0.06, 0.375], stone);
                for x in [-0.16, 0.08] {
                    part([x, 0.06, -0.04], [x + 0.08, 0.76, 0.04], wood);
                    part([x, 0.84, -0.04], [x + 0.08, 1.3, 0.04], wood);
                }
                part([-0.2, 0.76, -0.05], [0.2, 0.84, 0.05], wood);
                part([-0.3, 1.3, -0.06], [0.3, 1.38, 0.06], wood);
                part([-0.05, 1.38, -0.05], [0.05, 1.75, 0.05], wood);
                for x in [-0.39, 0.31] {
                    part([x, 0.72, -0.04], [x + 0.08, 1.36, 0.04], wood);
                }
                self.armor(armor, feet, Mat4::IDENTITY, [0.0; 4], light);
                if armor.chestplate == Block::Elytra {
                    self.wings(feet, false, plain([176, 168, 190]));
                }
                if *held != Block::Air {
                    let hand = feet
                        * Mat4::from_translation(Vec3::new(0.35, 0.75, -0.2))
                        * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
                    self.block(hand, *held, if held.is_flat() { 0.8 } else { 0.25 }, light);
                }
            }
            EntityKind::Boat {} => {
                let planks = block_layer(Block::Planks, IVec3::Y);
                let wood = |tint| Look {
                    front: planks,
                    rest: planks,
                    tint,
                    light,
                };
                let (floor, side, end) =
                    (wood([196, 196, 196]), wood(NO_TINT), wood([226, 226, 226]));
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(feet, min.into(), max.into(), look);
                };
                // Above the water, or we would see it inside.
                part([-0.56, 0.02, -0.95], [0.56, 0.2, 0.95], floor);
                part([-0.68, 0.06, -0.95], [-0.56, 0.52, 0.95], side);
                part([0.56, 0.06, -0.95], [0.68, 0.52, 0.95], side);
                part([-0.56, 0.06, 0.95], [0.56, 0.52, 1.07], end);
                part([-0.56, 0.06, -1.07], [0.56, 0.52, -0.95], end);
                part([-0.36, 0.1, -1.19], [0.36, 0.56, -1.07], end);
                for x in [-1.0, 1.0] {
                    let oar = feet
                        * Mat4::from_translation(Vec3::new(x * 0.64, 0.55, -0.3))
                        * Mat4::from_rotation_y(step * x * 0.8)
                        * Mat4::from_rotation_z(x * -0.45);
                    let from = |a: f32, b: f32| (a.min(b), a.max(b));
                    let (near, far) = from(x * -0.35, x * 0.75);
                    self.part(
                        oar,
                        Vec3::new(near, -0.03, -0.03),
                        Vec3::new(far, 0.03, 0.03),
                        side,
                    );
                    let (near, far) = from(x * 0.75, x * 1.15);
                    self.part(
                        oar,
                        Vec3::new(near, -0.02, -0.1),
                        Vec3::new(far, 0.02, 0.1),
                        end,
                    );
                }
            }
            EntityKind::Crystal {} => {
                let glow = |skin: Skin| Look {
                    light: Light::FULL,
                    ..look(skin, skin)
                };
                let up = 1.1 + (creature.age * 2.0).sin() * 0.15;
                let spin = Mat4::from_rotation_y(creature.age * 1.4)
                    * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_4)
                    * Mat4::from_rotation_z(0.615);
                let middle = Mat4::from_translation(position + Vec3::Y * up);
                let glass = block_layer(Block::Glass, IVec3::Y);
                let case = Look {
                    front: glass,
                    rest: glass,
                    ..glow(Skin::White)
                };
                self.part(middle * spin, Vec3::splat(-0.6), Vec3::splat(0.6), case);
                let inside = middle * spin * spin;
                self.part(inside, Vec3::splat(-0.45), Vec3::splat(0.45), case);
                let core = inside * spin;
                self.part(
                    core,
                    Vec3::splat(-0.3),
                    Vec3::splat(0.3),
                    glow(Skin::Crystal),
                );
            }
            EntityKind::Breath {} | EntityKind::Cloud {} => {
                let layer = block_layer(Block::Portal, IVec3::Y);
                let look = Look {
                    front: layer,
                    rest: layer,
                    tint: NO_TINT,
                    light: Light::FULL,
                };
                let is_cloud = matches!(creature.kind, EntityKind::Cloud {});
                let (count, wide) = if is_cloud { (26, 2.6) } else { (7, 0.35) };
                for i in 0..count {
                    // Evenly spread, each at its own pace.
                    let turn = i as f32 * 2.4 + creature.age * 0.7;
                    let far = ((i as f32 + 0.5) / count as f32).sqrt() * wide;
                    let up = 0.25 + ((creature.age * 0.5 + i as f32 * 0.37) % 1.0) * 0.7;
                    let half = 0.13 + (i % 3) as f32 * 0.04;
                    let place = position + Vec3::new(turn.cos() * far, up, turn.sin() * far);
                    let spin = Mat4::from_rotation_y(turn) * Mat4::from_rotation_x(turn * 1.3);
                    self.part(
                        Mat4::from_translation(place) * spin,
                        Vec3::splat(-half),
                        Vec3::splat(half),
                        look,
                    );
                }
            }
            EntityKind::Fireball { big } => {
                let half = Vec3::splat(if *big { 0.5 } else { 0.16 });
                let spin = Mat4::from_rotation_y(creature.age * 3.0)
                    * Mat4::from_rotation_x(creature.age * 4.0);
                let middle = Mat4::from_translation(position + Vec3::Y * half.y);
                let layer = block_layer(Block::Lava, IVec3::Y);
                let look = Look {
                    front: layer,
                    rest: layer,
                    tint: NO_TINT,
                    light: Light::FULL,
                };
                self.part(middle * spin, -half, half, look);
                let half = half.x as f64 * 1.5;
                self.flames(
                    middle * Mat4::from_translation(-Vec3::Y * half as f32),
                    (half, half * 2.4),
                    creature.age,
                );
            }
            EntityKind::Ghast { shooting } => {
                let face = if *shooting {
                    Skin::GhastOpenFace
                } else {
                    Skin::GhastFace
                };
                self.part(
                    feet,
                    Vec3::new(-1.8, 0.5, -1.8),
                    Vec3::new(1.8, 4.1, 1.8),
                    look(face, Skin::GhastHide),
                );
                let hide = look(Skin::GhastHide, Skin::GhastHide);
                for i in 0..9 {
                    let place = Vec3::new((i % 3) as f32 - 1.0, 0.5, (i / 3) as f32 - 1.0);
                    let wave = (creature.age * 1.6 + i as f32 * 1.9).sin() * 0.25;
                    let length = 1.1 + (i * 5 % 4) as f32 * 0.3;
                    self.part(
                        feet * Mat4::from_translation(place * Vec3::new(1.2, 1.0, 1.2))
                            * Mat4::from_rotation_x(wave),
                        Vec3::new(-0.2, -length, -0.2),
                        Vec3::new(0.2, 0.0, 0.2),
                        hide,
                    );
                }
            }
            EntityKind::Blaze {} => {
                let light = Light::FULL;
                let hide = Look {
                    light,
                    ..look(Skin::BlazeHide, Skin::BlazeHide)
                };
                // Rods that turn around it, in three rings.
                for i in 0..12 {
                    let ring = i / 4;
                    let turn = i as f32 * std::f32::consts::FRAC_PI_2
                        + creature.age * [2.2, -1.6, 1.2][ring];
                    let far = [0.55, 0.42, 0.3][ring];
                    let up =
                        0.95 - ring as f32 * 0.42 + (creature.age * 2.0 + i as f32).sin() * 0.08;
                    let place = Vec3::new(turn.cos() * far, up, turn.sin() * far);
                    self.part(
                        feet * Mat4::from_translation(place),
                        Vec3::new(-0.06, -0.25, -0.06),
                        Vec3::new(0.06, 0.25, 0.06),
                        hide,
                    );
                }
                self.part(
                    feet * Mat4::from_translation(Vec3::Y * 1.35) * head,
                    Vec3::new(-0.23, 0.0, -0.23),
                    Vec3::new(0.23, 0.46, 0.23),
                    Look {
                        light,
                        ..look(Skin::BlazeFace, Skin::BlazeHide)
                    },
                );
            }
            EntityKind::Phantom {} => {
                let flight = feet * Mat4::from_translation(Vec3::Y * 0.25) * head;
                let (skin, bones) = (plain([74, 90, 140]), plain([112, 128, 172]));
                self.part(
                    flight,
                    Vec3::new(-0.16, -0.1, -0.35),
                    Vec3::new(0.16, 0.1, 0.35),
                    skin,
                );
                self.part(
                    flight,
                    Vec3::new(-0.2, -0.1, -0.65),
                    Vec3::new(0.2, 0.12, -0.35),
                    skin,
                );
                let eyes = Look {
                    light: Light::FULL,
                    ..plain([150, 226, 118])
                };
                for x in [-0.13, 0.13] {
                    let eye = Vec3::new(x, 0.03, -0.655);
                    self.part(flight, eye - 0.04, eye + 0.04, eyes);
                }
                let wave = (creature.age * 4.0).sin();
                let tail = flight
                    * Mat4::from_translation(Vec3::Z * 0.35)
                    * Mat4::from_rotation_x(wave * 0.15);
                self.part(
                    tail,
                    Vec3::new(-0.07, -0.05, 0.0),
                    Vec3::new(0.07, 0.05, 0.7),
                    bones,
                );
                // Two halves each, the tip bends more.
                for side in [-1.0, 1.0] {
                    let mut wing = flight * Mat4::from_translation(Vec3::X * side * 0.14);
                    for (look, deep) in [(bones, 0.32), (skin, 0.24)] {
                        wing *= Mat4::from_rotation_z(side * wave * 0.35);
                        let tip = Vec3::X * side * 0.7;
                        let half = Vec3::new(0.0, 0.03, deep);
                        self.part(
                            wing,
                            tip.min(Vec3::ZERO) - half,
                            tip.max(Vec3::ZERO) + half,
                            look,
                        );
                        wing *= Mat4::from_translation(tip);
                    }
                }
            }
            EntityKind::Trident {} => {
                let flight = feet * head;
                let (metal, points) = (plain([92, 150, 144]), plain([150, 206, 196]));
                let mut bit = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(flight, min.into(), max.into(), look);
                };
                bit([-0.03, -0.03, -0.3], [0.03, 0.03, 1.0], metal);
                bit([-0.2, -0.03, -0.34], [0.2, 0.03, -0.28], metal);
                for x in [-0.17, 0.0, 0.17] {
                    let far = if x == 0.0 { -0.74 } else { -0.62 };
                    bit([x - 0.03, -0.03, far], [x + 0.03, 0.03, -0.34], points);
                }
            }
            EntityKind::Arrow {} => {
                let flight = feet * head;
                let mut bit = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(flight, min.into(), max.into(), look);
                };
                bit(
                    [-0.02, -0.02, -0.3],
                    [0.02, 0.02, 0.3],
                    plain([132, 100, 66]),
                );
                bit(
                    [-0.04, -0.04, -0.38],
                    [0.04, 0.04, -0.3],
                    plain([120, 122, 128]),
                );
                let feather = plain([232, 232, 228]);
                bit([-0.07, -0.01, 0.16], [0.07, 0.01, 0.32], feather);
                bit([-0.01, -0.07, 0.16], [0.01, 0.07, 0.32], feather);
            }
            EntityKind::Skull {} => {
                let half = Vec3::splat(0.2);
                let middle = Mat4::from_translation(Vec3::Y * half.y);
                self.part(
                    feet * middle,
                    -half,
                    half,
                    look(Skin::WitherFace, Skin::WitherHide),
                );
            }
            EntityKind::Wither { growing } => {
                // Pale while nothing hurts it.
                let hide = match growing {
                    true => Look {
                        tint: [132, 160, 210],
                        ..look(Skin::Bones, Skin::Bones)
                    },
                    false => look(Skin::WitherHide, Skin::WitherHide),
                };
                let face = Look {
                    front: Skin::WitherFace.layer(),
                    ..hide
                };
                let sway = (creature.age * 1.4).sin() * 0.08;
                let float = feet * Mat4::from_translation(Vec3::Y * (0.1 + sway));
                let mut part = |place: Mat4, min: [f32; 3], max: [f32; 3], look| {
                    self.part(float * place, min.into(), max.into(), look);
                };
                let still = Mat4::IDENTITY;
                part(still, [-0.95, 2.35, -0.14], [0.95, 2.63, 0.14], hide);
                part(still, [-0.12, 1.0, -0.12], [0.12, 2.35, 0.12], hide);
                for y in [1.3, 1.65, 2.0] {
                    part(still, [-0.42, y, -0.12], [0.42, y + 0.14, 0.12], hide);
                }
                let tail =
                    Mat4::from_translation(Vec3::Y * 1.05) * Mat4::from_rotation_x(-0.6 + sway);
                part(tail, [-0.11, -0.8, -0.11], [0.11, 0.0, 0.11], hide);
                for (x, y, half) in [(0.0, 2.63, 0.3), (-0.85, 2.6, 0.22), (0.85, 2.6, 0.22)] {
                    let neck = Mat4::from_translation(Vec3::new(x, y, 0.0)) * head;
                    part(neck, [-half, 0.0, -half], [half, half * 2.0, half], face);
                }
            }
            EntityKind::Skeleton { .. }
            | EntityKind::Stray { .. }
            | EntityKind::WitherSkeleton {} => {
                let is_dark = matches!(creature.kind, EntityKind::WitherSkeleton {});
                let (bone, rib, face, held) = match is_dark {
                    true => {
                        let hide = Skin::WitherHide;
                        (hide, hide, Skin::WitherSkullFace, Block::StoneSword)
                    }
                    false => (Skin::Bones, Skin::Ribs, Skin::SkeletonFace, Block::Bow),
                };
                let bones = look(bone, bone);
                limb(-0.12, 0.72, 0.0, step, 0.06, 0.72, bones);
                limb(0.12, 0.72, 0.0, -step, 0.06, 0.72, bones);
                limb(
                    -0.3,
                    1.33,
                    0.0,
                    if is_dark { -step * 0.6 } else { 1.3 },
                    0.06,
                    0.62,
                    bones,
                );
                limb(
                    0.3,
                    1.33,
                    0.0,
                    if is_dark {
                        step * 0.6 + hit * 1.6
                    } else {
                        1.45
                    },
                    0.06,
                    0.62,
                    bones,
                );
                self.part(
                    feet,
                    Vec3::new(-0.22, 0.72, -0.1),
                    Vec3::new(0.22, 1.37, 0.1),
                    look(rib, rib),
                );
                if let EntityKind::Stray { .. } = creature.kind {
                    // What is left of a coat, and a hood.
                    let cloth = plain([54, 72, 84]);
                    self.part(
                        feet,
                        Vec3::new(-0.25, 0.5, -0.13),
                        Vec3::new(0.25, 1.2, 0.13),
                        cloth,
                    );
                    self.part(
                        feet * Mat4::from_translation(Vec3::Y * 1.37) * head,
                        Vec3::new(-0.25, 0.3, -0.2),
                        Vec3::new(0.25, 0.48, 0.25),
                        cloth,
                    );
                }
                self.part(
                    feet * Mat4::from_translation(Vec3::Y * 1.37) * head,
                    Vec3::new(-0.22, 0.0, -0.22),
                    Vec3::new(0.22, 0.44, 0.22),
                    look(face, bone),
                );
                let hand = feet
                    * Mat4::from_translation(Vec3::new(0.3, 1.38, -0.62))
                    * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
                    * Mat4::from_rotation_z(-std::f32::consts::FRAC_PI_4);
                self.item(hand, held, 0.8, light);
                if let Some(gear) = gear {
                    let angles = [step, -step, 1.3, 1.45];
                    self.armor(&gear.armor, feet, head, angles, light);
                }
            }
            EntityKind::Witch { held } => {
                let robe = Look {
                    tint: match creature.is_hurt() {
                        true => HURT_TINT,
                        false => [96, 70, 116],
                    },
                    ..look(Skin::Robe, Skin::Robe)
                };
                let hat = plain([64, 56, 74]);
                let legs = look(Skin::Trousers, Skin::Trousers);
                limb(-0.1, 0.7, 0.0, step * 0.7, 0.1, 0.7, legs);
                limb(0.1, 0.7, 0.0, step * -0.7, 0.1, 0.7, legs);
                let mut part = |place: Mat4, min: [f32; 3], max: [f32; 3], look| {
                    self.part(place, min.into(), max.into(), look);
                };
                part(feet, [-0.26, 0.3, -0.17], [0.26, 1.42, 0.17], robe);
                let arms = feet
                    * Mat4::from_translation(Vec3::new(0.0, 1.1, -0.2))
                    * Mat4::from_rotation_x(0.7);
                part(arms, [-0.4, -0.12, -0.14], [0.4, 0.12, 0.14], robe);
                let neck = feet * Mat4::from_translation(Vec3::Y * 1.42) * head;
                let skin = look(Skin::VillagerHead, Skin::VillagerHead);
                let face = look(Skin::VillagerFace, Skin::VillagerHead);
                part(neck, [-0.23, 0.0, -0.23], [0.23, 0.5, 0.23], face);
                part(neck, [-0.06, 0.02, -0.35], [0.06, 0.24, -0.23], skin);
                let wart = plain([112, 126, 84]);
                part(neck, [0.0, 0.08, -0.38], [0.05, 0.13, -0.35], wart);
                // A wide hat, more and more crooked toward the top.
                part(neck, [-0.4, 0.46, -0.4], [0.4, 0.52, 0.4], hat);
                let band = plain([98, 128, 84]);
                part(neck, [-0.25, 0.52, -0.25], [0.25, 0.58, 0.25], band);
                let mut top = neck * Mat4::from_translation(Vec3::Y * 0.52);
                for half in [0.24, 0.16, 0.08] {
                    part(top, [-half, 0.0, -half], [half, 0.24, half], hat);
                    top *= Mat4::from_translation(Vec3::new(0.02, 0.2, 0.03))
                        * Mat4::from_rotation_x(0.22);
                }
                if *held != Block::Air {
                    let hand = neck * Mat4::from_translation(Vec3::new(0.12, -0.02, -0.42));
                    self.item(hand, *held, 0.4, light);
                }
            }
            EntityKind::Shulker { open } => {
                let shell = block_layer(Block::Purpur, IVec3::X);
                let shell = Look {
                    front: shell,
                    rest: shell,
                    ..look(Skin::White, Skin::White)
                };
                // The lid goes up, and something looks at us.
                let lid = if *open { 0.85 } else { 0.5 };
                let mut part = |min: [f32; 3], max: [f32; 3], look| {
                    self.part(feet, min.into(), max.into(), look);
                };
                part([-0.48, 0.0, -0.48], [0.48, 0.5, 0.48], shell);
                part([-0.5, lid, -0.5], [0.5, lid + 0.5, 0.5], shell);
                part([-0.2, 0.4, -0.2], [0.2, 0.84, 0.2], plain([214, 206, 146]));
                for side in [-1.0, 1.0] {
                    let x = side * 0.1;
                    let eye = plain([40, 30, 44]);
                    part([x - 0.04, 0.62, -0.21], [x + 0.04, 0.7, 0.21], eye);
                }
            }
            EntityKind::Bullet {} => {
                let spin = Mat4::from_translation(position + Vec3::Y * 0.16)
                    * Mat4::from_rotation_y(creature.age * 5.0)
                    * Mat4::from_rotation_x(creature.age * 3.0);
                let bright = Look {
                    light: Light::FULL,
                    ..plain([222, 206, 232])
                };
                for half in [
                    Vec3::new(0.16, 0.05, 0.16),
                    Vec3::new(0.05, 0.16, 0.16),
                    Vec3::new(0.16, 0.16, 0.05),
                ] {
                    self.part(spin, -half, half, bright);
                }
            }
            EntityKind::Silverfish {} => {
                // From its head to its tail, which sways.
                let sway = (creature.age * 9.0).sin();
                for (i, (half, height)) in [(0.1, 0.13), (0.15, 0.2), (0.19, 0.26), (0.13, 0.18)]
                    .into_iter()
                    .chain([(0.08, 0.12), (0.05, 0.08)])
                    .enumerate()
                {
                    let z = i as f32 * 0.13 - 0.36;
                    let x = sway * 0.03 * (i as f32 - 2.0);
                    let dark = 1.0 - (i % 2) as f32 * 0.12;
                    let color = [150.0, 152.0, 158.0].map(|part| (part * dark) as u8);
                    self.part(
                        feet,
                        Vec3::new(x - half, 0.0, z - 0.065),
                        Vec3::new(x + half, height, z + 0.065),
                        plain(color),
                    );
                }
                for side in [-0.05, 0.05] {
                    self.part(
                        feet,
                        Vec3::new(side - 0.02, 0.06, -0.44),
                        Vec3::new(side + 0.02, 0.1, -0.42),
                        plain([24, 24, 26]),
                    );
                }
            }
            EntityKind::Slime { size } => {
                let half = *size as f32 * 0.255;
                let (min, max) = (
                    Vec3::new(-half, 0.0, -half),
                    Vec3::new(half, half * 2.0, half),
                );
                self.part(feet, min, max, look(Skin::SlimeFace, Skin::SlimeHide));
            }
            EntityKind::Spider {} | EntityKind::CaveSpider {} => {
                let hide = look(Skin::SpiderHide, Skin::SpiderHide);
                for i in 0..8 {
                    let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let pair = (i / 2) as f32;
                    // Neighbours don't move together.
                    let phase = creature.step * 1.5 + pair * 1.6 + side;
                    let turn = (pair - 1.5) * -0.45 + phase.sin() * creature.step_size * 0.4;
                    let lift = phase.cos().max(0.0) * creature.step_size * 0.3;
                    let hip = feet
                        * Mat4::from_translation(Vec3::new(side * 0.14, 0.45, pair * 0.1 - 0.2))
                        * Mat4::from_rotation_y(turn * side)
                        * Mat4::from_rotation_z(side * (lift - 0.42));
                    let (from, to) = (side.min(0.0) * 0.95, side.max(0.0) * 0.95);
                    self.part(
                        hip,
                        Vec3::new(from, -0.05, -0.05),
                        Vec3::new(to, 0.05, 0.05),
                        hide,
                    );
                }
                for (min, max) in [
                    (Vec3::new(-0.18, 0.28, -0.25), Vec3::new(0.18, 0.62, 0.2)),
                    (Vec3::new(-0.34, 0.26, 0.15), Vec3::new(0.34, 0.8, 0.85)),
                ] {
                    self.part(feet, min, max, hide);
                }
                self.part(
                    feet * Mat4::from_translation(Vec3::new(0.0, 0.45, -0.22)) * head,
                    Vec3::new(-0.25, -0.22, -0.46),
                    Vec3::new(0.25, 0.24, 0.0),
                    look(Skin::SpiderFace, Skin::SpiderHide),
                );
            }
            EntityKind::Enderman { angry, held } => {
                let dark = look(Skin::EndermanHide, Skin::EndermanHide);
                limb(-0.12, 1.3, 0.0, step * 0.6, 0.065, 1.3, dark);
                limb(0.12, 1.3, 0.0, step * -0.6, 0.065, 1.3, dark);
                // Both arms ahead around what it carries.
                let is_carrying = *held != Block::Air;
                let swing = if is_carrying { 0.0 } else { step * 0.5 };
                let hands = if is_carrying { 0.5 } else { hit * 1.6 };
                limb(-0.31, 2.1, 0.0, hands - swing, 0.065, 1.35, dark);
                limb(0.31, 2.1, 0.0, hands + swing, 0.065, 1.35, dark);
                if is_carrying {
                    let place = feet * Mat4::from_translation(Vec3::new(0.0, 1.05, -0.58));
                    self.block(place, *held, 0.5, light);
                }
                self.part(
                    feet,
                    Vec3::new(-0.24, 1.3, -0.13),
                    Vec3::new(0.24, 2.12, 0.13),
                    dark,
                );
                let neck = feet * Mat4::from_translation(Vec3::Y * 2.12) * head;
                // Its mouth opens wide.
                let open = if *angry { 0.14 } else { 0.0 };
                self.part(
                    neck,
                    Vec3::new(-0.23, 0.0, -0.23),
                    Vec3::new(0.23, 0.08, 0.23),
                    dark,
                );
                self.part(
                    neck,
                    Vec3::new(-0.24, 0.06 + open, -0.24),
                    Vec3::new(0.24, 0.5 + open, 0.24),
                    look(Skin::EndermanFace, Skin::EndermanHide),
                );
            }
            EntityKind::Player { .. }
            | EntityKind::Zombie { .. }
            | EntityKind::Husk { .. }
            | EntityKind::Drowned { .. }
            | EntityKind::Piglin { .. } => {
                let is_piglin = matches!(creature.kind, EntityKind::Piglin { .. });
                let is_husk = matches!(creature.kind, EntityKind::Husk { .. });
                let is_zombie = is_piglin
                    || is_husk
                    || matches!(
                        creature.kind,
                        EntityKind::Zombie { .. } | EntityKind::Drowned { .. }
                    );
                let (face, back, arm, shirt) = if is_piglin {
                    let hide = Skin::PiglinHide;
                    (Skin::PiglinFace, hide, hide, hide)
                } else if is_husk {
                    let hide = Skin::HuskHide;
                    (Skin::HuskFace, hide, hide, Skin::HuskShirt)
                } else if is_zombie {
                    (
                        Skin::ZombieFace,
                        Skin::ZombieArm,
                        Skin::ZombieArm,
                        Skin::ZombieShirt,
                    )
                } else {
                    (Skin::Face, Skin::Hair, Skin::Arm, Skin::Shirt)
                };
                // Zombies keep their arms in front of them.
                let arms = match creature.kind {
                    EntityKind::Zombie { .. }
                    | EntityKind::Husk { .. }
                    | EntityKind::Drowned { .. }
                    | EntityKind::Piglin { angry: true } => 1.4,
                    _ => 0.0,
                };
                let legs = if is_piglin {
                    Skin::PiglinHide
                } else if is_husk {
                    Skin::HuskShirt
                } else {
                    Skin::Trousers
                };
                let legs = look(legs, legs);
                let is_hidden = matches!(creature.kind, EntityKind::Player { hidden: true, .. });
                let quiet = if is_zombie { 0.15 } else { 1.0 };
                let mut right = arms + step * quiet + hit * 1.6;
                let mut left = arms - step * quiet;
                let mut in_hands = [(Block::Air, 1.0, false), (Block::Air, -1.0, false)];
                if let EntityKind::Player {
                    held,
                    other,
                    guards,
                    ..
                } = creature.kind
                {
                    let in_right = held == Block::Shield;
                    if guards {
                        *(if in_right { &mut right } else { &mut left }) = 0.9;
                    }
                    in_hands = [
                        (held, 1.0, guards && in_right),
                        (other, -1.0, guards && !in_right),
                    ];
                }
                if let Some(gear) = gear {
                    in_hands[0].0 = gear.held;
                }
                if !is_hidden {
                    limb(-0.13, 0.72, 0.0, legs_step[0], 0.12, 0.72, legs);
                    limb(0.13, 0.72, 0.0, legs_step[1], 0.12, 0.72, legs);
                    limb(-0.35, 1.35, 0.0, left, 0.1, 0.65, look(arm, arm));
                    limb(0.35, 1.35, 0.0, right, 0.1, 0.65, look(arm, arm));
                    self.part(
                        feet,
                        Vec3::new(-0.25, 0.72, -0.13),
                        Vec3::new(0.25, 1.37, 0.13),
                        look(shirt, shirt),
                    );
                    self.part(
                        feet * Mat4::from_translation(Vec3::Y * 1.37) * head,
                        Vec3::new(-0.22, 0.0, -0.22),
                        Vec3::new(0.22, 0.44, 0.22),
                        look(face, back),
                    );
                }
                for (held, side, guards) in in_hands {
                    if held == Block::Air {
                        continue;
                    }
                    if held == Block::Shield {
                        let place = if guards {
                            Mat4::from_translation(Vec3::new(0.12 * side, 1.0, -0.5))
                        } else {
                            Mat4::from_translation(Vec3::new(0.52 * side, 0.85, -0.05))
                                * Mat4::from_rotation_y(-side * std::f32::consts::FRAC_PI_2)
                        };
                        self.shield(feet * place, 0.95, look(Skin::White, Skin::White));
                        continue;
                    }
                    let angle = if side > 0.0 { right } else { left };
                    let hand = feet
                        * Mat4::from_translation(Vec3::new(0.35 * side, 1.35, 0.0))
                        * Mat4::from_rotation_x(angle)
                        * Mat4::from_translation(Vec3::new(0.0, -0.62, -0.05))
                        * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
                    if held.is_flat() {
                        let grip = Mat4::from_translation(Vec3::new(0.2, 0.2, 0.0));
                        self.item(hand * grip, held, 0.8, light);
                    } else {
                        let ahead = Mat4::from_translation(Vec3::X * 0.18);
                        self.block(hand * ahead, held, 0.25, light);
                    }
                }
                if is_piglin {
                    let neck = feet * Mat4::from_translation(Vec3::Y * 1.37) * head;
                    let hide = look(Skin::PigHide, Skin::PigHide);
                    self.part(
                        neck,
                        Vec3::new(-0.1, 0.06, -0.3),
                        Vec3::new(0.1, 0.2, -0.22),
                        hide,
                    );
                }
                let armor = match &creature.kind {
                    EntityKind::Player { armor, .. } => Some(armor),
                    _ => gear.map(|gear| &gear.armor),
                };
                if let Some(armor) = armor {
                    let angles = [legs_step[0], legs_step[1], left, right];
                    self.armor(armor, feet, head, angles, light);
                    if armor.chestplate == Block::Elytra {
                        self.wings(feet, is_gliding, plain([176, 168, 190]));
                    }
                }
            }
        }
    }
}

/// Draws [`Boxes`] on the graphics card.
pub struct BoxPainter {
    pipeline: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    /// Reused every frame, replaced by a bigger one when needed.
    vertices: wgpu::Buffer,
    count: u32,
    without_shadow: u32,
}

impl BoxPainter {
    pub fn new(device: &wgpu::Device, layouts: &[&wgpu::BindGroupLayout]) -> Self {
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32, 4 => Unorm8x4
            ],
        })];
        let options = || PipelineOptions {
            label: "boxes",
            source: concat!(
                include_str!("shaders/view.wgsl"),
                include_str!("shaders/boxes.wgsl")
            )
            .into(),
            layouts,
            buffers: &buffers,
            targets: &SURFACE_TARGETS,
            depth: gpu::depth_state(true),
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        };
        let pipeline = gpu::create_pipeline(device, options());
        let shadow = gpu::create_pipeline(
            device,
            PipelineOptions {
                label: "box shadows",
                fragment: "fragment_shadow",
                targets: &[],
                ..options()
            },
        );
        Self {
            pipeline,
            shadow,
            vertices: gpu::create_vertex_buffer(device, 256 * 1024),
            count: 0,
            without_shadow: 0,
        }
    }

    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, boxes: &Boxes) {
        gpu::refill(
            device,
            queue,
            &mut self.vertices,
            bytemuck::cast_slice(&boxes.vertices),
        );
        self.count = boxes.vertices.len() as u32;
        self.without_shadow = boxes.without_shadow as u32;
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        self.draw_with(pass, &self.pipeline, 0);
    }

    pub fn draw_shadow(&self, pass: &mut wgpu::RenderPass) {
        self.draw_with(pass, &self.shadow, self.without_shadow);
    }

    fn draw_with(&self, pass: &mut wgpu::RenderPass, pipeline: &wgpu::RenderPipeline, start: u32) {
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(start..self.count, 0..1);
    }
}
