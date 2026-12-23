use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

use crate::gpu::DEPTH_FORMAT;

const TEXTURE_SIZE: u32 = 16;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 3],
    uv: [f32; 2],
    light: f32,
}

/// One textured cube, from (0, 0, 0) to (1, 1, 1).
pub struct Cube {
    pipeline: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    to_screen: wgpu::Buffer,
    bindings: wgpu::BindGroup,
}

impl Cube {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("cube.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cube"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32],
                })],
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

        let (vertices, indices) = cube_mesh();
        let to_screen = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("to_screen"),
            size: size_of::<Mat4>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let texture = create_dirt_texture(device, queue).create_view(&Default::default());
        // Default sampler = nearest pixel: keeps the blocky look.
        let sampler = device.create_sampler(&Default::default());
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cube"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: to_screen.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&texture),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        Self {
            vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cube vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("cube indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            index_count: indices.len() as u32,
            pipeline,
            to_screen,
            bindings,
        }
    }

    pub fn place(&self, queue: &wgpu::Queue, to_screen: Mat4) {
        queue.write_buffer(
            &self.to_screen,
            0,
            bytemuck::cast_slice(&to_screen.to_cols_array()),
        );
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
    }
}

/// 4 corners and 2 triangles per face. Corners go counter-clockwise seen from
/// outside: that is how the GPU knows which side of a triangle to skip.
fn cube_mesh() -> (Vec<Vertex>, Vec<u16>) {
    // (outward direction, texture right, texture up, light)
    let faces = [
        (Vec3::Y, Vec3::X, Vec3::NEG_Z, 1.0),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z, 0.4),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y, 0.6),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y, 0.6),
        (Vec3::Z, Vec3::X, Vec3::Y, 0.8),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y, 0.8),
    ];
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (out, right, up, light) in faces {
        let first = vertices.len() as u16;
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let position =
                Vec3::splat(0.5) + (out + right * (2.0 * u - 1.0) + up * (2.0 * v - 1.0)) / 2.0;
            vertices.push(Vertex {
                position: position.to_array(),
                uv: [u, 1.0 - v],
                light,
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
    (vertices, indices)
}

/// Brown pixels of varying brightness. Placeholder until real block textures.
fn create_dirt_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::Texture {
    let pixels: Vec<u8> = (0..TEXTURE_SIZE * TEXTURE_SIZE)
        .flat_map(|i| {
            let shade = (i.wrapping_mul(2_654_435_761) >> 27) as u8;
            [118 + shade, 80 + shade, 50 + shade, 255]
        })
        .collect();
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("dirt"),
            size: wgpu::Extent3d {
                width: TEXTURE_SIZE,
                height: TEXTURE_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
        Default::default(),
        &pixels,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{camera::Camera, gpu};
    use glam::DVec3;

    #[test]
    fn every_triangle_faces_outward() {
        let (vertices, indices) = cube_mesh();
        for triangle in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(vertices[triangle[i] as usize].position));
            let outward = (a + b + c) / 3.0 - Vec3::splat(0.5);
            assert!((b - a).cross(c - a).dot(outward) > 0.0);
        }
    }

    /// Draws into an image instead of a window, then reads the pixels back.
    #[test]
    #[ignore = "needs a graphics card"]
    fn cube_is_visible_in_front_of_the_camera() {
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

        let mut camera = Camera::new(DVec3::new(-0.7, 1.8, 2.2));
        camera.turn(0.6, -0.6);
        let cube = Cube::new(&device, &queue, format);
        cube.place(&queue, camera.matrix_for(DVec3::ZERO, 1.0));
        let mut encoder = device.create_command_encoder(&Default::default());
        cube.draw(&mut gpu::begin_pass(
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
        let is_brown = |x: u32, y: u32| {
            let i = ((y * SIZE + x) * 4) as usize;
            data[i] > data[i + 2]
        };
        assert!(is_brown(SIZE / 2, SIZE / 2), "cube missing");
        assert!(!is_brown(2, 2), "sky missing");
    }
}
