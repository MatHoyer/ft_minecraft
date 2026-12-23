use glam::IVec3;
use world::{Block, CHUNK_SIZE, Chunk, Dyed, World, shown_parts};

use crate::{lamp_light::LampLight, sky_light::SkyLight, textures::block_layer};

/// 8 bytes, because there will be millions of these.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// Inside the chunk, from 0 to CHUNK_SIZE.
    pub position: [u8; 3],
    /// Layer of the texture array, without what doesn't fit: see `face`.
    texture: u8,
    /// 0 or 1 to the right, plus 2 at the bottom, plus 4 for each 60th of a
    /// block it is lowered: the surface of liquids.
    pub uv: u8,
    /// The light of torches, up to 255.
    pub lamp: u8,
    /// Index in FACES, or PLANT, then the rest of the layer from the 4th bit,
    /// and SHAPED.
    face: u8,
    /// How much of the sky's light gets there, up to 255. Low in caves.
    pub sky: u8,
}

const PLANT: u8 = 6;
/// Its corners are between two blocks: each coordinate also has a number of
/// sixteenths, 2 bits above the position, and the other 2 instead of `uv`.
const SHAPED: u8 = 128;

fn pack(layer: u16, face: u8) -> (u8, u8) {
    (layer as u8, face | (layer >> 8 << 3) as u8)
}

/// See `Vertex::uv`.
const LOWERINGS: f32 = 60.0;

pub struct Face {
    pub out: IVec3,
    /// Directions of the texture's right and up.
    pub right: IVec3,
    pub up: IVec3,
}

/// The shaders rely on this order.
pub const FACES: [Face; 6] = [
    face(IVec3::Y, IVec3::X, IVec3::NEG_Z),
    face(IVec3::NEG_Y, IVec3::X, IVec3::Z),
    face(IVec3::X, IVec3::NEG_Z, IVec3::Y),
    face(IVec3::NEG_X, IVec3::Z, IVec3::Y),
    face(IVec3::Z, IVec3::X, IVec3::Y),
    face(IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y),
];

const fn face(out: IVec3, right: IVec3, up: IVec3) -> Face {
    Face { out, right, up }
}

#[derive(Default)]
pub struct Mesh {
    pub solid: Vec<Vertex>,
    /// Apart, because we see through it: it must be drawn after the rest.
    pub water: Vec<Vertex>,
    /// How many cubes have at least one visible face.
    pub cubes: u32,
}

/// The visible faces of a chunk, 4 corners each. Corners go counter-clockwise
/// seen from outside: that is how the GPU knows which side of a triangle to skip.
pub fn chunk_mesh(
    world: &World,
    chunk_position: IVec3,
    light: &SkyLight,
    lamps: &LampLight,
) -> Mesh {
    let mut mesh = Mesh::default();
    let Some(chunk) = world.chunk(chunk_position) else {
        return mesh;
    };
    if chunk.is_only(Block::Air) {
        return mesh;
    }
    let origin = chunk_position * CHUNK_SIZE;
    // Looking in our own chunk first avoids a slow map lookup per neighbour.
    let block_at = |local| {
        if Chunk::contains(local) {
            chunk.get(local)
        } else {
            world.block(origin + local)
        }
    };
    let light_at = |local: IVec3| light.at(local.with_y(origin.y + local.y));
    // The average around a corner of a face, or each block would be a flat square.
    let lamp_at = |front: IVec3, right: IVec3, up: IVec3| {
        if lamps.is_empty() {
            return 0;
        }
        let around = [IVec3::ZERO, right, up, right + up].map(|side| front + side);
        let open = around.into_iter().filter(|b| !block_at(*b).is_opaque());
        let (sum, count) = open.fold((0, 0), |(sum, count), block| {
            (sum + lamps.at(origin + block) as u32, count + 1)
        });
        (sum / count.max(1)) as u8
    };
    // The surface of liquids goes down smoothly, from corner to corner.
    let lowered_at = |local: IVec3, block: Block, x: i32, z: i32| {
        let (mut sum, mut weight) = (0.0, 0.0);
        for (dx, dz) in [(0, 0), (x, 0), (0, z), (x, z)] {
            let place = local + IVec3::new(dx, 0, dz);
            let other = block_at(place);
            if block_at(place + IVec3::Y).is_same_liquid(block) {
                return 0;
            }
            if other.is_same_liquid(block) {
                // Sources stay flat.
                let share = if other.is_source() { 10.0 } else { 1.0 };
                sum += other.fullness() * share;
                weight += share;
            } else if !other.is_solid() {
                weight += 1.0;
            }
        }
        ((1.0 - sum / weight) * LOWERINGS) as u8
    };
    for y in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let local = IVec3::new(x, y, z);
                let block = block_at(local);
                if block == Block::Air || block.is_model() {
                    continue;
                }
                if block.is_plant() || block == Block::Cobweb {
                    let lamp = lamps.at(origin + local);
                    add_plant(&mut mesh.solid, local, block, light_at(local), lamp);
                    mesh.cubes += 1;
                    continue;
                }
                if let Some(ends) = block.rail_ends() {
                    let lamp = lamps.at(origin + local);
                    add_rail(&mut mesh.solid, local, block, ends, light_at(local), lamp);
                    mesh.cubes += 1;
                    continue;
                }
                if block == Block::Campfire {
                    let lamp = lamps.at(origin + local);
                    let fire = Block::Fire;
                    add_plant(&mut mesh.solid, local, fire, light_at(local), lamp);
                }
                if block.is_shaped() {
                    let beside = |side| block_at(local + side);
                    let vertices = match block.dyed() {
                        Some((Dyed::Pane, _)) => &mut mesh.water,
                        _ => &mut mesh.solid,
                    };
                    add_shaped(vertices, local, block, beside, light_at, lamp_at);
                    mesh.cubes += 1;
                    continue;
                }
                let (is_water, is_liquid) = (block.is_water(), block.is_liquid());
                let is_glass = block.is_stained_glass();
                let mut exposed = false;
                // No green under the snow.
                let is_snowy = block.is_grass() && block_at(local + IVec3::Y).layers() > 0;
                let shown = if is_snowy { Block::Dirt } else { block };
                for (index, face) in FACES.iter().enumerate() {
                    let neighbour = block_at(local + face.out);
                    if neighbour.is_opaque() && !(is_liquid && face.out == IVec3::Y)
                        || neighbour == block
                        || is_liquid && neighbour.is_same_liquid(block)
                    {
                        continue;
                    }
                    exposed = true;
                    let (mut texture, face_and_layer) =
                        pack(block_layer(shown, face.out), index as u8);
                    // The shader of water has no images, only colors: 0 is water.
                    if is_water {
                        texture = 0;
                    } else if let Some((Dyed::Glass, color)) = block.dyed() {
                        texture = color as u8 + 1;
                    }
                    let vertices = if is_water || is_glass {
                        &mut mesh.water
                    } else {
                        &mut mesh.solid
                    };
                    for (u, v) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                        let from_center =
                            face.out + face.right * (2 * u - 1) + face.up * (2 * v - 1);
                        let lowered = if is_liquid && from_center.y > 0 {
                            lowered_at(local, block, from_center.x, from_center.z)
                        } else {
                            0
                        };
                        vertices.push(Vertex {
                            position: (local + (from_center + 1) / 2).to_array().map(|n| n as u8),
                            texture,
                            uv: u as u8 | (1 - v as u8) << 1 | lowered << 2,
                            lamp: match block.is_lava() {
                                true => 255,
                                false => lamp_at(
                                    local + face.out,
                                    face.right * (2 * u - 1),
                                    face.up * (2 * v - 1),
                                ),
                            },
                            face: face_and_layer,
                            sky: light_at(local + face.out),
                        });
                    }
                }
                mesh.cubes += exposed as u32;
            }
        }
    }
    mesh
}

/// `light_at` and `lamp_at` are those of `chunk_mesh`.
fn add_shaped(
    vertices: &mut Vec<Vertex>,
    local: IVec3,
    block: Block,
    beside: impl Fn(IVec3) -> Block,
    light_at: impl Fn(IVec3) -> u8,
    lamp_at: impl Fn(IVec3, IVec3, IVec3) -> u8,
) {
    // Ladders have holes.
    let material = match block.base() {
        // Its face is on one side only.
        Block::WitherSkull => block,
        Block::Ladder => Block::Ladder,
        Block::CocoaBeans => block,
        _ => block.material(),
    };
    let parts = shown_parts(block, &beside);
    for part in &parts {
        for (index, face) in FACES.iter().enumerate() {
            let is_positive = face.out.max_element() > 0;
            let (end, border) = match is_positive {
                true => (part.max, 16),
                false => (part.min, 0),
            };
            let is_at_border = (end * face.out.abs()).element_sum() == border;
            let neighbour = beside(face.out);
            // Slabs next to each other hide their sides.
            let is_same = parts.len() == 1 && neighbour == block && face.out.y == 0;
            // Panes only reach the border to join something.
            let is_pane = block.is_pane();
            let is_joined = is_pane && (face.out.y == 0 || neighbour == block);
            if is_at_border && (neighbour.is_opaque() || is_same || is_joined) {
                continue;
            }
            let front = if is_at_border {
                local + face.out
            } else {
                local
            };
            // Its side is what it looks like in hand.
            let side = match material.base() {
                Block::Anvil
                | Block::ChippedAnvil
                | Block::DamagedAnvil
                | Block::ChorusPlant
                | Block::ChorusFlower
                | Block::BrewingStand
                | Block::Hopper
                | Block::Campfire
                | Block::EndRod => IVec3::Y,
                Block::CocoaBeans if face.out.y == 0 => block.facing(),
                Block::Trapdoor | Block::IronTrapdoor => {
                    let size = part.max - part.min;
                    let is_thin = size.dot(face.right.abs()).min(size.dot(face.up.abs())) < 4;
                    if is_thin { IVec3::Y } else { IVec3::Z }
                }
                // The thin side.
                _ if is_pane && (part.max - part.min).dot(face.right.abs()) < 3 => IVec3::Y,
                _ => face.out,
            };
            let (mut texture, layer_and_face) = pack(block_layer(material, side), index as u8);
            // See the shader of water.
            if let Some((Dyed::Pane, color)) = block.dyed() {
                texture = color as u8 + 1;
            }
            for (u, v) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
                let (right, up) = (face.right * u, face.up * v);
                let is_far = (face.out + right + up).cmpgt(IVec3::ZERO);
                let (position, uv) =
                    pack_corner(local * 16 + IVec3::select(is_far, part.max, part.min));
                vertices.push(Vertex {
                    position,
                    texture,
                    uv,
                    lamp: lamp_at(front, right, up),
                    face: layer_and_face | SHAPED,
                    sky: light_at(front),
                });
            }
        }
    }
}

/// The position and the `uv` of a corner given in sixteenths. See `SHAPED`.
fn pack_corner(corner: IVec3) -> ([u8; 3], u8) {
    let sixteenths = (corner % 16).as_u8vec3();
    let packed: glam::U8Vec3 = (corner / 16).as_u8vec3() | (sixteenths & 3) << 6;
    let high: glam::U8Vec3 = sixteenths >> 2;
    (packed.to_array(), high.x | high.y << 2 | high.z << 4)
}

/// An image on the ground or on a slope, visible from both sides.
fn add_rail(
    vertices: &mut Vec<Vertex>,
    local: IVec3,
    block: Block,
    ends: [IVec3; 2],
    sky: u8,
    lamp: u8,
) {
    let (texture, face) = pack(block_layer(block, IVec3::Y), 0);
    let corners = [(0, 1), (1, 1), (1, 0), (0, 0)].map(|(x, z)| {
        let from_middle = IVec3::new(x * 2 - 1, 0, z * 2 - 1);
        let is_high = |end: &IVec3| end.y > 0 && end.with_y(0).dot(from_middle) > 0;
        let y = 1 + 16 * ends.iter().any(is_high) as i32;
        pack_corner(local * 16 + IVec3::new(x * 16, y, z * 16))
    });
    for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
        for (position, uv) in order.map(|i| corners[i]) {
            vertices.push(Vertex {
                position,
                texture,
                uv,
                lamp,
                face: face | SHAPED,
                sky,
            });
        }
    }
}

/// Two crossed images, each visible from both sides.
fn add_plant(vertices: &mut Vec<Vertex>, local: IVec3, block: Block, sky: u8, lamp: u8) {
    let (texture, face) = pack(block_layer(block, IVec3::X), PLANT);
    for (from, to) in [
        ((0, 0), (1, 1)),
        ((1, 1), (0, 0)),
        ((1, 0), (0, 1)),
        ((0, 1), (1, 0)),
    ] {
        for (u, v) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
            let (x, z) = if u == 0 { from } else { to };
            vertices.push(Vertex {
                position: (local + IVec3::new(x, v, z)).to_array().map(|n| n as u8),
                texture,
                uv: u | (1 - v as u8) << 1,
                lamp,
                face,
                sky,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use glam::{IVec2, Vec3Swizzles};
    use std::sync::Arc;

    fn world_with(blocks: impl IntoIterator<Item = IVec3>) -> World {
        let mut world = World::default();
        for x in -1..1 {
            let air = std::array::from_fn(|_| Arc::new(Chunk::filled(Block::Air)));
            world.columns.insert(IVec2::new(x, 0), air);
        }
        for position in blocks {
            assert!(world.set_block(position, Block::Stone));
        }
        world
    }

    fn mesh(world: &World, position: IVec3) -> Mesh {
        let light = SkyLight::new(world, position.xz());
        chunk_mesh(world, position, &light, &LampLight::default())
    }

    #[test]
    fn faces_and_layers_share_their_bits() {
        assert_eq!(pack(255, PLANT), (255, 6));
        assert_eq!(pack(256, 0), (0, 0b1000));
        assert_eq!(pack(2047, PLANT), (255, 0b111110));
        assert_eq!(pack(2047, PLANT).1 & SHAPED, 0);
    }

    #[test]
    fn slabs_end_between_two_blocks() {
        let mut world = world_with([IVec3::splat(31) - IVec3::Y]);
        world.set_block(IVec3::splat(31), Block::StoneSlab);
        let vertices = mesh(&world, IVec3::ZERO).solid;
        let slab: Vec<_> = vertices.iter().filter(|v| v.face & SHAPED != 0).collect();
        assert_eq!(slab.len(), 5 * 4, "not its bottom");
        let height = |v: &Vertex| {
            let sixteenths = v.position[1] >> 6 | (v.uv >> 2 & 3) << 2;
            (v.position[1] & 63) as f32 + sixteenths as f32 / 16.0
        };
        let top = slab.iter().map(|v| height(v)).fold(0.0, f32::max);
        assert_eq!((top, height(slab[0])), (31.5, 31.5));
        assert!(slab.iter().any(|v| v.position[0] == 32), "up to the border");
    }

    #[test]
    fn every_face_of_a_lone_block_faces_outward() {
        let world = world_with([IVec3::splat(31)]);
        let vertices = mesh(&world, IVec3::ZERO).solid;
        assert_eq!(vertices.len(), 6 * 4);
        for corners in vertices.chunks(4) {
            let [a, b, c, d] =
                [0, 1, 2, 3].map(|i| Vec3::from(corners[i].position.map(|n| n as f32)));
            let outward = (a + b + c + d) / 4.0 - Vec3::splat(31.5);
            assert_eq!((b - a).cross(c - a), outward * 2.0);
            assert_eq!((c - a).cross(d - a), outward * 2.0);
        }
    }

    #[test]
    fn faces_between_two_chunks_are_hidden() {
        let world = world_with([IVec3::new(-1, 5, 0), IVec3::new(0, 5, 0)]);
        assert_eq!(mesh(&world, IVec3::NEG_X).solid.len() / 4, 5);
        assert_eq!(mesh(&world, IVec3::ZERO).solid.len() / 4, 5);
    }

    #[test]
    fn water_only_shows_where_it_meets_air() {
        let mut world = world_with([IVec3::new(5, 5, 5)]);
        for y in [6, 7] {
            world.set_block(IVec3::new(5, y, 5), Block::Water);
        }
        let mesh = mesh(&world, IVec3::ZERO);
        assert_eq!(mesh.solid.len() / 4, 6, "stone is visible through water");
        assert_eq!(mesh.water.len() / 4, 4 + 5);
    }

    #[test]
    fn stained_glass_is_drawn_with_water() {
        let mut world = world_with([]);
        for (x, block) in [(5, Block::RedStainedGlass), (6, Block::RedStainedGlass)] {
            world.set_block(IVec3::new(x, 5, 5), block);
        }
        world.set_block(IVec3::new(7, 5, 5), Block::Water);
        let mesh = mesh(&world, IVec3::ZERO);
        let count = |texture| mesh.water.iter().filter(|v| v.texture == texture).count() / 4;
        assert!(mesh.solid.is_empty());
        assert_eq!((count(15), count(0)), (10, 6));
        world.set_block(IVec3::new(5, 5, 9), Block::CyanStainedGlassPane);
        let mesh = self::mesh(&world, IVec3::ZERO);
        assert!(mesh.solid.is_empty());
        let pane: Vec<_> = mesh.water.iter().filter(|v| v.texture == 10).collect();
        assert_eq!(pane.len() / 4, 6);
        assert!(pane.iter().all(|v| v.face & SHAPED != 0));
    }

    #[test]
    fn flowing_water_slopes_down() {
        let mut world = world_with([]);
        for (x, block) in [
            (5, Block::Water),
            (6, Block::WaterFlow7),
            (7, Block::WaterFlow6),
        ] {
            world.set_block(IVec3::new(x, 5, 5), block);
        }
        let vertices = mesh(&world, IVec3::ZERO).water;
        let top = vertices.iter().filter(|v| v.face & 7 == 0);
        let mut heights: Vec<(u8, u8)> = top.map(|v| (v.position[0], v.uv >> 2)).collect();
        heights.sort_unstable();
        heights.dedup();
        // The first corner also touches the air behind.
        heights.remove(0);
        assert!(
            heights.is_sorted_by_key(|(_, lowered)| *lowered),
            "{heights:?}"
        );
        assert!(heights[0].1 < heights.last().unwrap().1);
    }

    #[test]
    fn a_full_chunk_only_shows_its_outside() {
        let blocks = (0..CHUNK_SIZE.pow(3)).map(|i| IVec3::new(i % 32, 32 + i / 32 % 32, i / 1024));
        let world = world_with(blocks);
        assert_eq!(mesh(&world, IVec3::Y).solid.len() / 4, 6 * 32 * 32);
    }
}
