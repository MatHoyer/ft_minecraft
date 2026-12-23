use std::collections::HashMap;

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use world::{
    Block, CHUNK_SIZE, COLUMN_CHUNKS, Column, Pool, VIEW_COLUMNS, World, background_threads,
    columns_around, split,
};

use crate::{
    chunks::Chunks,
    mesh::{Mesh, chunk_mesh},
    sky_light::SkyLight,
};

/// Sending meshes to the graphics card takes time: spread them over frames.
const MAX_UPLOADS_PER_FRAME: usize = 4;

struct Meshed {
    position: IVec2,
    version: u32,
    meshes: Box<[Mesh; COLUMN_CHUNKS]>,
}

/// The part of the world the server gave us, and its meshes, which are built
/// in the background.
pub struct Terrain {
    pub world: World,
    pool: Pool<Meshed>,
    /// For columns whose mesh is up to date, or being built: which version.
    /// Jobs can finish in any order, this tells which result is the last one.
    versions: HashMap<IVec2, u32>,
    last_version: u32,
    /// Columns we see, nearest first.
    offsets: Vec<IVec2>,
}

impl Terrain {
    pub fn new() -> Self {
        Self {
            world: World::default(),
            pool: Pool::new(background_threads()),
            versions: HashMap::new(),
            last_version: 0,
            offsets: columns_around(VIEW_COLUMNS),
        }
    }

    pub fn insert(&mut self, position: IVec2, column: Column) {
        self.world.columns.insert(position, column);
    }

    pub fn remove(&mut self, chunks: &mut Chunks, position: IVec2) {
        self.world.columns.remove(&position);
        self.versions.remove(&position);
        for y in 0..COLUMN_CHUNKS as i32 {
            chunks.remove(IVec3::new(position.x, y, position.y));
        }
    }

    pub fn set_block(&mut self, position: IVec3, block: Block) {
        self.world.set_block(position, block);
        // Forgetting the version makes a new mesh start. A block on a border
        // also shows or hides faces of the next column.
        for side in [IVec3::ZERO, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            self.versions.remove(&split(position + side).0.xz());
        }
    }

    pub fn update(&mut self, device: &wgpu::Device, chunks: &mut Chunks, camera: DVec3) {
        for _ in 0..MAX_UPLOADS_PER_FRAME {
            let Some(done) = self.pool.finished() else {
                break;
            };
            if self.versions.get(&done.position) == Some(&done.version) {
                for (y, mesh) in done.meshes.iter().enumerate() {
                    let position = IVec3::new(done.position.x, y as i32, done.position.y);
                    chunks.insert(device, position, mesh);
                }
            }
        }
        self.start_jobs((camera / CHUNK_SIZE as f64).floor().as_ivec3().xz());
    }

    fn start_jobs(&mut self, center: IVec2) {
        for offset in &self.offsets {
            if self.pool.is_full() {
                return;
            }
            let position = center + offset;
            if self.versions.contains_key(&position) {
                continue;
            }
            let Some(world) = self.world.neighbourhood(position) else {
                continue;
            };
            self.last_version = self.last_version.wrapping_add(1);
            let version = self.last_version;
            self.versions.insert(position, version);
            self.pool.run(move || {
                let light = SkyLight::new(&world, position);
                let meshes = std::array::from_fn(|y| {
                    let position = IVec3::new(position.x, y as i32, position.y);
                    chunk_mesh(&world, position, &light)
                });
                Meshed {
                    position,
                    version,
                    meshes: Box::new(meshes),
                }
            });
        }
    }

    /// True once everything within view distance is ready to be drawn.
    #[cfg(test)]
    pub fn is_ready(&self, camera: DVec3) -> bool {
        let center = (camera / CHUNK_SIZE as f64).floor().as_ivec3().xz();
        self.pool.is_idle()
            && self
                .offsets
                .iter()
                .all(|offset| self.versions.contains_key(&(center + offset)))
    }
}
