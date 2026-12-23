use std::collections::HashMap;

use glam::{IVec3, Mat4};
use wgpu::util::DeviceExt;
use world::{CHUNK_SIZE, CHUNK_VOLUME};

use crate::{
    frustum::Frustum,
    gpu::{self, DEPTH_FORMAT, PipelineOptions},
    mesh::{Mesh, Vertex},
};

/// Reached when every other block is air, like a 3D checkerboard.
const MAX_FACES_PER_CHUNK: u32 = CHUNK_VOLUME as u32 / 2 * 6;

/// Draws the chunks of the world.
pub struct Chunks {
    solid: wgpu::RenderPipeline,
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
        layouts: &[&wgpu::BindGroupLayout],
        format: wgpu::TextureFormat,
    ) -> Self {
        let create = |label, fragment, cull_mode, writes_depth, blend| {
            gpu::create_pipeline(
                device,
                PipelineOptions {
                    label,
                    source: concat!(
                        include_str!("shaders/view.wgsl"),
                        include_str!("shaders/chunks.wgsl")
                    )
                    .into(),
                    fragment,
                    layouts,
                    buffers: &[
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
                    ],
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    depth: Some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(writes_depth),
                        depth_compare: Some(wgpu::CompareFunction::Greater),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    cull_mode,
                    ..Default::default()
                },
            )
        };
        let solid = create("chunks", "fragment", Some(wgpu::Face::Back), true, None);
        // Both sides, to see the surface from under water.
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        let water = create("water", "fragment_water", None, false, blend);
        let indices: Vec<u32> = (0..MAX_FACES_PER_CHUNK)
            .flat_map(|face| [0, 1, 2, 0, 2, 3].map(|corner| face * 4 + corner))
            .collect();
        Self {
            solid,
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

    pub fn look_from(&mut self, camera_chunk: IVec3, to_screen: Mat4) {
        self.camera_chunk = camera_chunk;
        self.frustum = Frustum::new(to_screen);
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats::default();
        for (_, mesh) in self.visible() {
            stats.chunks += 1;
            stats.cubes += mesh.cubes;
            for faces in [&mesh.solid, &mesh.water].into_iter().flatten() {
                stats.triangles += faces.index_count / 3;
            }
        }
        stats
    }

    fn visible(&self) -> impl Iterator<Item = (&IVec3, &GpuMesh)> {
        self.meshes.iter().filter(|(position, _)| {
            let corner = ((*position - self.camera_chunk) * CHUNK_SIZE).as_vec3();
            self.frustum.sees_box(corner, corner + CHUNK_SIZE as f32)
        })
    }

    /// The view and the block textures must already be bound.
    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.solid);
        self.draw_faces(pass, |mesh| mesh.solid.as_ref());
    }

    /// After everything else, because we see through it.
    pub fn draw_water(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.water);
        self.draw_faces(pass, |mesh| mesh.water.as_ref());
    }

    fn draw_faces(&self, pass: &mut wgpu::RenderPass, faces: impl Fn(&GpuMesh) -> Option<&Faces>) {
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (_, mesh) in self.visible() {
            if let Some(faces) = faces(mesh) {
                pass.set_vertex_buffer(0, faces.vertices.slice(..));
                pass.set_vertex_buffer(1, mesh.chunk_position.slice(..));
                pass.draw_indexed(0..faces.index_count, 0, 0..1);
            }
        }
    }
}
