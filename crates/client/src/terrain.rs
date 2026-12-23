use std::collections::HashSet;

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use world::{
    CHUNK_SIZE, COLUMN_CHUNKS, Column, Pool, VIEW_COLUMNS, World, background_threads,
    columns_around,
};
use worldgen::Generator;

use crate::{
    chunks::Chunks,
    mesh::{Mesh, chunk_mesh},
    sky_light::SkyLight,
};

/// Sending meshes to the graphics card takes time: spread them over frames.
const MAX_UPLOADS_PER_FRAME: usize = 4;

enum Done {
    Generated(IVec2, Column),
    Meshed(IVec2, Box<[Mesh; COLUMN_CHUNKS]>),
}

/// Loads the world around the camera, in the background.
pub struct Terrain {
    pub world: World,
    generator: Generator,
    pool: Pool<Done>,
    /// Columns being generated.
    generating: HashSet<IVec2>,
    /// Columns whose mesh is up to date, or being built.
    meshed: HashSet<IVec2>,
    /// Columns to load, relative to the camera. One more than we see, because
    /// a mesh depends on the neighbours.
    offsets: Vec<IVec2>,
}

impl Terrain {
    pub fn new(seed: u32) -> Self {
        Self {
            world: World::default(),
            generator: Generator::new(seed),
            pool: Pool::new(background_threads()),
            generating: HashSet::new(),
            meshed: HashSet::new(),
            offsets: columns_around(VIEW_COLUMNS + 1),
        }
    }

    pub fn update(&mut self, device: &wgpu::Device, chunks: &mut Chunks, camera: DVec3) {
        let center = (camera / CHUNK_SIZE as f64).floor().as_ivec3().xz();
        self.unload(chunks, center);
        self.collect(device, chunks, center);
        self.start_jobs(center);
    }

    /// True once everything within view distance is ready to be drawn.
    #[cfg(test)]
    pub fn is_loaded(&self, camera: DVec3) -> bool {
        let center = (camera / CHUNK_SIZE as f64).floor().as_ivec3().xz();
        self.pool.is_idle()
            && columns_around(VIEW_COLUMNS)
                .iter()
                .all(|offset| self.meshed.contains(&(center + offset)))
    }

    fn unload(&mut self, chunks: &mut Chunks, center: IVec2) {
        let Self { world, meshed, .. } = self;
        world.columns.retain(|position, _| {
            let keep = is_near(*position, center);
            if !keep && meshed.remove(position) {
                for y in 0..COLUMN_CHUNKS as i32 {
                    chunks.remove(IVec3::new(position.x, y, position.y));
                }
            }
            keep
        });
    }

    fn collect(&mut self, device: &wgpu::Device, chunks: &mut Chunks, center: IVec2) {
        for _ in 0..MAX_UPLOADS_PER_FRAME {
            match self.pool.finished() {
                Some(Done::Generated(position, column)) => {
                    self.generating.remove(&position);
                    if is_near(position, center) {
                        self.world.columns.insert(position, column);
                    }
                }
                // Not in the list: it was unloaded in the meantime.
                Some(Done::Meshed(position, meshes)) if self.meshed.contains(&position) => {
                    for (y, mesh) in meshes.iter().enumerate() {
                        let position = IVec3::new(position.x, y as i32, position.y);
                        chunks.insert(device, position, mesh);
                    }
                }
                Some(Done::Meshed(..)) => {}
                None => return,
            }
        }
    }

    fn start_jobs(&mut self, center: IVec2) {
        for offset in &self.offsets {
            if self.pool.is_full() {
                return;
            }
            let position = center + offset;
            if !self.world.columns.contains_key(&position) {
                if self.generating.insert(position) {
                    let generator = self.generator;
                    self.pool
                        .run(move || Done::Generated(position, generator.column(position)));
                }
            } else if !self.meshed.contains(&position)
                && let Some(world) = self.world.neighbourhood(position)
            {
                self.meshed.insert(position);
                self.pool.run(move || {
                    let light = SkyLight::new(&world, position);
                    let meshes = std::array::from_fn(|y| {
                        chunk_mesh(&world, IVec3::new(position.x, y as i32, position.y), &light)
                    });
                    Done::Meshed(position, Box::new(meshes))
                });
            }
        }
    }
}

/// A bit more than what we load, so that walking back and forth over a border
/// doesn't load the same columns again and again.
fn is_near(position: IVec2, center: IVec2) -> bool {
    (position - center).length_squared() <= (VIEW_COLUMNS + 3).pow(2)
}
