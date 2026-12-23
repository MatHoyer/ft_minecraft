use std::collections::HashMap;

use glam::IVec3;
use wgpu::util::DeviceExt;
use world::{CHUNK_SIZE, CHUNK_VOLUME, World};

use crate::{
    camera::Camera,
    gpu::DEPTH_FORMAT,
    mesh::{Vertex, chunk_mesh},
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
        // Default sampler = nearest pixel: keeps the blocky look.
        let sampler = device.create_sampler(&Default::default());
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
        }
    }

    /// Call when a chunk appears, disappears or changes, and for its neighbours:
    /// their border faces depend on it.
    pub fn update(&mut self, device: &wgpu::Device, world: &World, chunk_position: IVec3) {
        let vertices = chunk_mesh(world, chunk_position);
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
            vertices: buffer("chunk vertices", bytemuck::cast_slice(&vertices)),
            chunk_position: buffer(
                "chunk position",
                bytemuck::cast_slice(&chunk_position.to_array()),
            ),
            index_count: vertices.len() as u32 / 4 * 6,
        };
        self.meshes.insert(chunk_position, mesh);
    }

    pub fn look_from(&self, queue: &wgpu::Queue, camera: &Camera, aspect: f32) {
        let size = CHUNK_SIZE as f64;
        let chunk = (camera.position / size).floor();
        let to_screen = camera.matrix_for(chunk * size, aspect);
        let view = View {
            to_screen: to_screen.to_cols_array(),
            camera_chunk: chunk.as_ivec3().to_array(),
            padding: 0,
        };
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        for mesh in self.meshes.values() {
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, mesh.chunk_position.slice(..));
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu;
    use glam::DVec3;
    use world::{Block, Chunk};

    /// Draws into an image instead of a window, then reads the pixels back.
    #[test]
    #[ignore = "needs a graphics card"]
    fn block_is_visible_in_front_of_the_camera() {
        const SIZE: u32 = 256;
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let size = wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        };
        let image = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let pixels = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (SIZE * SIZE * 4) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        // As far as the world goes, and with the camera in another chunk.
        let chunk_position = IVec3::new(156_000, 2, -156_000);
        let corner = (chunk_position * CHUNK_SIZE).as_dvec3();
        let mut camera = Camera::new(corner + DVec3::new(-0.7, 1.8, 2.2));
        camera.turn(0.6, -0.6);
        let mut chunk = Chunk::empty();
        chunk.set(IVec3::ZERO, Block::Grass);
        let mut world = World::default();
        world.chunks.insert(chunk_position, chunk);

        let mut chunks = Chunks::new(&device, &queue, format);
        chunks.update(&device, &world, chunk_position);
        chunks.look_from(&queue, &camera, 1.0);
        let mut encoder = device.create_command_encoder(&Default::default());
        chunks.draw(&mut gpu::begin_pass(
            &mut encoder,
            &image.create_view(&Default::default()),
            &gpu::create_depth(&device, SIZE, SIZE),
        ));
        encoder.copy_texture_to_buffer(
            image.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &pixels,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE * 4),
                    rows_per_image: None,
                },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        pixels
            .slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = pixels.slice(..).get_mapped_range().unwrap().to_vec();

        if let Ok(path) = std::env::var("SAVE_FRAME") {
            let rgb = data.chunks(4).flat_map(|p| [p[0], p[1], p[2]]);
            let ppm = format!("P6 {SIZE} {SIZE} 255\n").into_bytes();
            std::fs::write(path, ppm.into_iter().chain(rgb).collect::<Vec<_>>()).unwrap();
        }
        let is_block = |x: u32, y: u32| {
            let i = ((y * SIZE + x) * 4) as usize;
            data[i + 1] > data[i + 2]
        };
        assert!(is_block(SIZE / 2, SIZE / 2), "block missing");
        assert!(!is_block(2, 2), "sky missing");
    }
}
