use glam::IVec3;
use world::{Block, CHUNK_SIZE, Chunk, World};

use crate::textures::Texture;

/// 8 bytes, because there will be millions of these.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// Inside the chunk, from 0 to CHUNK_SIZE.
    pub position: [u8; 3],
    pub texture: u8,
    /// These three are 0 to 255 here, and 0.0 to 1.0 in the shader.
    pub uv: [u8; 2],
    pub light: u8,
    /// The GPU wants attributes to be 4 bytes long.
    pub padding: u8,
}

struct Face {
    out: IVec3,
    /// Directions of the texture's right and up.
    right: IVec3,
    up: IVec3,
    light: u8,
}

const FACES: [Face; 6] = [
    face(IVec3::Y, IVec3::X, IVec3::NEG_Z, 255),
    face(IVec3::NEG_Y, IVec3::X, IVec3::Z, 102),
    face(IVec3::X, IVec3::NEG_Z, IVec3::Y, 153),
    face(IVec3::NEG_X, IVec3::Z, IVec3::Y, 153),
    face(IVec3::Z, IVec3::X, IVec3::Y, 204),
    face(IVec3::NEG_Z, IVec3::NEG_X, IVec3::Y, 204),
];

const fn face(out: IVec3, right: IVec3, up: IVec3, light: u8) -> Face {
    Face {
        out,
        right,
        up,
        light,
    }
}

/// The faces of a chunk that touch air, 4 corners each. Corners go
/// counter-clockwise seen from outside: that is how the GPU knows which side
/// of a triangle to skip.
pub fn chunk_mesh(world: &World, chunk_position: IVec3) -> Vec<Vertex> {
    let mut vertices = Vec::new();
    let Some(chunk) = world.chunk(chunk_position) else {
        return vertices;
    };
    if chunk.is_only(Block::Air) {
        return vertices;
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
    for y in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let local = IVec3::new(x, y, z);
                let block = block_at(local);
                if block == Block::Air {
                    continue;
                }
                for face in &FACES {
                    if block_at(local + face.out) == Block::Air {
                        add_face(&mut vertices, local, block, face);
                    }
                }
            }
        }
    }
    vertices
}

fn add_face(vertices: &mut Vec<Vertex>, local: IVec3, block: Block, face: &Face) {
    let texture = Texture::of(block, face.out) as u8;
    for (u, v) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
        let from_center = face.out + face.right * (2 * u - 1) + face.up * (2 * v - 1);
        let position = local + (from_center + 1) / 2;
        vertices.push(Vertex {
            position: position.to_array().map(|n| n as u8),
            texture,
            uv: [u as u8 * 255, (1 - v) as u8 * 255],
            light: face.light,
            padding: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec2;
    use glam::Vec3;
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

    #[test]
    fn every_face_of_a_lone_block_faces_outward() {
        let world = world_with([IVec3::splat(31)]);
        let vertices = chunk_mesh(&world, IVec3::ZERO);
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
        assert_eq!(chunk_mesh(&world, IVec3::NEG_X).len() / 4, 5);
        assert_eq!(chunk_mesh(&world, IVec3::ZERO).len() / 4, 5);
    }

    #[test]
    fn a_full_chunk_only_shows_its_outside() {
        let blocks = (0..CHUNK_SIZE.pow(3)).map(|i| IVec3::new(i % 32, 32 + i / 32 % 32, i / 1024));
        let world = world_with(blocks);
        assert_eq!(chunk_mesh(&world, IVec3::Y).len() / 4, 6 * 32 * 32);
    }
}
