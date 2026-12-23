use std::collections::HashMap;

use glam::{IVec3, Mat4};
use wgpu::util::DeviceExt;
use world::{CHUNK_SIZE, CHUNK_VOLUME};

use crate::{
    frustum::Frustum,
    gpu::{self, PipelineOptions, SURFACE_TARGETS},
    mesh::{Mesh, Vertex},
};

/// Reached when every other block is air, like a 3D checkerboard.
const MAX_FACES_PER_CHUNK: u32 = CHUNK_VOLUME as u32 / 2 * 6;

/// Draws the chunks of the world.
pub struct Chunks {
    solid: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    water: wgpu::RenderPipeline,
    /// Every face is 2 triangles over 4 corners, so all chunks share these.
    indices: wgpu::Buffer,
    meshes: HashMap<IVec3, GpuMesh>,
    camera_chunk: IVec3,
    /// Relative to the camera chunk.
    frustum: Frustum,
}

/// What is drawn this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub chunks: u32,
    pub cubes: u32,
    pub triangles: u32,
}

struct GpuMesh {
    chunk_position: wgpu::Buffer,
    solid: Option<Faces>,
    water: Option<Faces>,
    cubes: u32,
}

struct Faces {
    vertices: wgpu::Buffer,
    index_count: u32,
}

impl Chunks {
    pub fn new(
        device: &wgpu::Device,
        solid_layouts: &[&wgpu::BindGroupLayout],
        water_layouts: &[&wgpu::BindGroupLayout],
        format: wgpu::TextureFormat,
    ) -> Self {
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Uint8x4, 1 => Uint8x4],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<IVec3>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![2 => Sint32x3],
            }),
        ];
        let solid_options = || PipelineOptions {
            label: "chunks",
            source: concat!(
                include_str!("shaders/view.wgsl"),
                include_str!("shaders/unpack.wgsl"),
                include_str!("shaders/chunks.wgsl")
            )
            .into(),
            layouts: solid_layouts,
            buffers: &buffers,
            targets: &SURFACE_TARGETS,
            depth: gpu::depth_state(true),
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        };
        let solid = gpu::create_pipeline(device, solid_options());
        let shadow = gpu::create_pipeline(
            device,
            PipelineOptions {
                label: "chunk shadows",
                fragment: "fragment_shadow",
                targets: &[],
                ..solid_options()
            },
        );
        let water = gpu::create_pipeline(
            device,
            PipelineOptions {
                label: "water",
                source: format!(
                    "{}const TINTS = array({});",
                    concat!(
                        include_str!("shaders/view.wgsl"),
                        include_str!("shaders/surfaces.wgsl"),
                        include_str!("shaders/shadow.wgsl"),
                        include_str!("shaders/unpack.wgsl"),
                        include_str!("shaders/water.wgsl")
                    ),
                    world::COLORS
                        .iter()
                        .map(|color| {
                            let [r, g, b] = color.light;
                            format!("vec3<f32>({r}, {g}, {b}),")
                        })
                        .collect::<String>(),
                )
                .into(),
                layouts: water_layouts,
                buffers: &buffers,
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                // The depth is being read by the shader: it can't be written.
                depth: gpu::depth_state(false),
                // Both sides, to see the surface from under water.
                cull_mode: None,
                ..Default::default()
            },
        );
        let indices: Vec<u32> = (0..MAX_FACES_PER_CHUNK)
            .flat_map(|face| [0, 1, 2, 0, 2, 3].map(|corner| face * 4 + corner))
            .collect();
        Self {
            solid,
            shadow,
            water,
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("face indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            meshes: HashMap::new(),
            camera_chunk: IVec3::ZERO,
            frustum: Frustum::default(),
        }
    }

    pub fn insert(&mut self, device: &wgpu::Device, chunk_position: IVec3, mesh: &Mesh) {
        if mesh.solid.is_empty() && mesh.water.is_empty() {
            self.meshes.remove(&chunk_position);
            return;
        }
        let buffer = |label: &str, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let faces = |vertices: &[Vertex]| {
            (!vertices.is_empty()).then(|| Faces {
                vertices: buffer("chunk vertices", bytemuck::cast_slice(vertices)),
                index_count: vertices.len() as u32 / 4 * 6,
            })
        };
        let mesh = GpuMesh {
            chunk_position: buffer("chunk position", bytemuck::bytes_of(&chunk_position)),
            solid: faces(&mesh.solid),
            water: faces(&mesh.water),
            cubes: mesh.cubes,
        };
        self.meshes.insert(chunk_position, mesh);
    }

    pub fn remove(&mut self, chunk_position: IVec3) {
        self.meshes.remove(&chunk_position);
    }

    pub fn clear(&mut self) {
        self.meshes.clear();
    }

    pub fn look_from(&mut self, camera_chunk: IVec3, to_screen: Mat4) {
        self.camera_chunk = camera_chunk;
        self.frustum = Frustum::new(to_screen);
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats::default();
        for mesh in self.visible() {
            stats.chunks += 1;
            stats.cubes += mesh.cubes;
            for faces in [&mesh.solid, &mesh.water].into_iter().flatten() {
                stats.triangles += faces.index_count / 3;
            }
        }
        stats
    }

    fn visible(&self) -> impl Iterator<Item = &GpuMesh> {
        self.inside(&self.frustum)
    }

    fn inside(&self, frustum: &Frustum) -> impl Iterator<Item = &GpuMesh> {
        self.meshes
            .iter()
            .filter(|(position, _)| {
                let corner = ((*position - self.camera_chunk) * CHUNK_SIZE).as_vec3();
                frustum.sees_box(corner, corner + CHUNK_SIZE as f32)
            })
            .map(|(_, mesh)| mesh)
    }

    /// The view and the block textures must already be bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.solid);
        self.draw_faces(pass, self.visible().filter_map(|mesh| mesh.solid_faces()));
    }

    /// Everything that could throw a shadow in what `to_shadow` covers.
    pub fn draw_shadow(&self, pass: &mut wgpu::RenderPass, to_shadow: Mat4) {
        pass.set_pipeline(&self.shadow);
        let frustum = Frustum::new(to_shadow);
        let faces = self.inside(&frustum).filter_map(|mesh| mesh.solid_faces());
        self.draw_faces(pass, faces);
    }

    /// After everything else, because we see through it. The view and the
    /// surfaces behind must already be bound.
    pub fn draw_water(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.water);
        self.draw_faces(pass, self.visible().filter_map(|mesh| mesh.water_faces()));
    }

    fn draw_faces<'a>(
        &self,
        pass: &mut wgpu::RenderPass,
        meshes: impl Iterator<Item = (&'a wgpu::Buffer, &'a Faces)>,
    ) {
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (chunk_position, faces) in meshes {
            pass.set_vertex_buffer(0, faces.vertices.slice(..));
            pass.set_vertex_buffer(1, chunk_position.slice(..));
            pass.draw_indexed(0..faces.index_count, 0, 0..1);
        }
    }
}

impl GpuMesh {
    fn solid_faces(&self) -> Option<(&wgpu::Buffer, &Faces)> {
        Some((&self.chunk_position, self.solid.as_ref()?))
    }

    fn water_faces(&self) -> Option<(&wgpu::Buffer, &Faces)> {
        Some((&self.chunk_position, self.water.as_ref()?))
    }
}
