use std::collections::HashMap;

use glam::IVec3;
use wgpu::util::DeviceExt;
use world::{CHUNK_SIZE, CHUNK_VOLUME};

use crate::{
    camera::Camera, frustum::Frustum, gpu::DEPTH_FORMAT, mesh::Vertex,
    textures::create_texture_array,
};

/// Reached when every other block is air, like a 3D checkerboard.
const MAX_FACES_PER_CHUNK: u32 = CHUNK_VOLUME as u32 / 2 * 6;

/// Same layout as `View` in the shader.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct View {
    to_screen: [f32; 16],
    camera_chunk: [i32; 3],
    padding: i32,
}

/// Draws the chunks of the world.
pub struct Chunks {
    pipeline: wgpu::RenderPipeline,
    view: wgpu::Buffer,
    bindings: wgpu::BindGroup,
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
    pub triangles: u32,
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    chunk_position: wgpu::Buffer,
    index_count: u32,
}

impl Chunks {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("chunks.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("chunks"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Uint8x4, 1 => Unorm8x4],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: size_of::<IVec3>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![2 => Sint32x3],
                    }),
                ],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });

        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let textures = create_texture_array(device, queue);
        // Up close, keep the pixels sharp for the blocky look.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("chunks"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&textures),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let indices: Vec<u32> = (0..MAX_FACES_PER_CHUNK)
            .flat_map(|face| [0, 1, 2, 0, 2, 3].map(|corner| face * 4 + corner))
            .collect();

        Self {
            pipeline,
            view,
            bindings,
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

    pub fn insert(&mut self, device: &wgpu::Device, chunk_position: IVec3, vertices: &[Vertex]) {
        if vertices.is_empty() {
            self.meshes.remove(&chunk_position);
            return;
        }
        let buffer = |label, contents| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let mesh = GpuMesh {
            vertices: buffer("chunk vertices", bytemuck::cast_slice(vertices)),
            chunk_position: buffer(
                "chunk position",
                bytemuck::cast_slice(&chunk_position.to_array()),
            ),
            index_count: vertices.len() as u32 / 4 * 6,
        };
        self.meshes.insert(chunk_position, mesh);
    }

    pub fn remove(&mut self, chunk_position: IVec3) {
        self.meshes.remove(&chunk_position);
    }

    pub fn look_from(&mut self, queue: &wgpu::Queue, camera: &Camera, aspect: f32) {
        let size = CHUNK_SIZE as f64;
        let chunk = (camera.position / size).floor();
        let to_screen = camera.matrix_for(chunk * size, aspect);
        self.camera_chunk = chunk.as_ivec3();
        self.frustum = Frustum::new(to_screen);
        let view = View {
            to_screen: to_screen.to_cols_array(),
            camera_chunk: self.camera_chunk.to_array(),
            padding: 0,
        };
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
    }

    pub fn stats(&self) -> Stats {
        let mut stats = Stats::default();
        for (_, mesh) in self.visible() {
            stats.chunks += 1;
            stats.triangles += mesh.index_count / 3;
        }
        stats
    }

    fn visible(&self) -> impl Iterator<Item = (&IVec3, &GpuMesh)> {
        self.meshes.iter().filter(|(position, _)| {
            let corner = ((*position - self.camera_chunk) * CHUNK_SIZE).as_vec3();
            self.frustum.sees_box(corner, corner + CHUNK_SIZE as f32)
        })
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for (_, mesh) in self.visible() {
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, mesh.chunk_position.slice(..));
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
    }
}
