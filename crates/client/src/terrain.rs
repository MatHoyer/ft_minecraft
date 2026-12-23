use std::collections::HashMap;

use glam::{DVec3, IVec2, IVec3, Vec3Swizzles};
use world::{
    Block, CHUNK_SIZE, COLUMN_CHUNKS, Column, Pool, VIEW_COLUMNS, World, background_threads,
    columns_around, split,
};

use crate::{
    chunks::Chunks,
    lamp_light::{BRIGHTEST, LampLight, find},
    mesh::{Mesh, chunk_mesh},
    sky_light::SkyLight,
};

/// Sending meshes to the graphics card takes time: spread them over frames.
const MAX_UPLOADS_PER_FRAME: usize = 4;

/// A column and the 8 around it.
const AROUND: [(i32, i32); 9] = [
    (0, 0),
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

struct Meshed {
    position: IVec2,
    version: u32,
    meshes: Box<[Mesh; COLUMN_CHUNKS]>,
    light: LampLight,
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
    /// The torches of each column that has some.
    lamps: HashMap<IVec2, Vec<IVec3>>,
    /// Their light, for what moves.
    lamp_light: HashMap<IVec2, LampLight>,
    /// The doors and beds, which are not in the meshes.
    models: HashMap<IVec2, Vec<IVec3>>,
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
            lamps: HashMap::new(),
            models: HashMap::new(),
            lamp_light: HashMap::new(),
            offsets: columns_around(VIEW_COLUMNS),
        }
    }

    pub fn insert(&mut self, position: IVec2, column: Column) {
        let lamps = find(position, &column, |block| block.light() > 0);
        if !lamps.is_empty() {
            self.lamps.insert(position, lamps);
            for (x, z) in AROUND {
                self.versions.remove(&(position + IVec2::new(x, z)));
            }
        }
        let models = find(position, &column, Block::is_model);
        if !models.is_empty() {
            self.models.insert(position, models);
        }
        self.world.columns.insert(position, column);
    }

    pub fn remove(&mut self, chunks: &mut Chunks, position: IVec2) {
        self.world.columns.remove(&position);
        self.versions.remove(&position);
        self.lamps.remove(&position);
        self.models.remove(&position);
        self.lamp_light.remove(&position);
        for y in 0..COLUMN_CHUNKS as i32 {
            chunks.remove(IVec3::new(position.x, y, position.y));
        }
    }

    pub fn set_block(&mut self, position: IVec3, block: Block) {
        let column = split(position).0.xz();
        let mut changes_light = !self.lamps_around(column).is_empty();
        let before = self.world.block(position);
        self.world.set_block(position, block);
        if before.is_switch_of(block) && block.is_model() {
            // Not in the meshes, and it doesn't shine: circuits can be fast.
            return;
        }
        if self.world.block(position) == block {
            let models = self.models.entry(column).or_default();
            models.retain(|model| *model != position);
            if block.is_model() {
                models.push(position);
            }
        }
        let lamps = self.lamps.entry(column).or_default();
        lamps.retain(|lamp| *lamp != position);
        if block.light() > 0 {
            lamps.push(position);
            changes_light = true;
        }
        if lamps.is_empty() {
            self.lamps.remove(&column);
        }
        // Forgetting the version makes a new mesh start. A block on a border
        // also shows or hides faces of the next column.
        for side in [IVec3::ZERO, IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            self.versions.remove(&split(position + side).0.xz());
        }
        if changes_light {
            for (x, z) in AROUND {
                let reached = position + IVec3::new(x, 0, z) * BRIGHTEST;
                self.versions.remove(&split(reached).0.xz());
            }
        }
    }

    /// Those whose light can reach a column.
    fn lamps_around(&self, column: IVec2) -> Vec<IVec3> {
        AROUND
            .iter()
            .filter_map(|(x, z)| self.lamps.get(&(column + IVec2::new(*x, *z))))
            .flatten()
            .copied()
            .collect()
    }

    pub fn models(&self) -> impl Iterator<Item = (IVec3, Block)> {
        let positions = self.models.values().flatten();
        positions.map(|position| (*position, self.world.block(*position)))
    }

    /// The light of torches there, up to 255.
    pub fn lamp_at(&self, position: IVec3) -> u8 {
        self.lamp_light
            .get(&split(position).0.xz())
            .map_or(0, |light| light.at(position))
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
                if done.light.is_empty() {
                    self.lamp_light.remove(&done.position);
                } else {
                    self.lamp_light.insert(done.position, done.light);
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
            let lamps = self.lamps_around(position);
            self.pool.run(move || {
                let lamp_light = LampLight::new(&world, position, &lamps);
                let light = SkyLight::new(&world, position);
                let meshes = std::array::from_fn(|y| {
                    let position = IVec3::new(position.x, y as i32, position.y);
                    chunk_mesh(&world, position, &light, &lamp_light)
                });
                Meshed {
                    position,
                    version,
                    meshes: Box::new(meshes),
                    light: lamp_light,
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
