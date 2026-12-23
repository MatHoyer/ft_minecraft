use glam::{IVec3, Mat4, Vec3};
use world::CHUNK_SIZE;

use crate::{
    camera::Camera,
    chunks::Chunks,
    gpu::{self, DEPTH_FORMAT, PipelineOptions},
    models::{BoxPainter, Boxes},
    textures::BlockTextures,
    ui::{Ui, UiPainter},
};

/// Same layout as `View` in the shaders.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct View {
    to_screen: Mat4,
    from_screen: Mat4,
    camera: Vec3,
    time: f32,
    camera_chunk: IVec3,
    padding: u32,
}

/// What to draw this frame, besides the chunks.
pub struct Scene<'a> {
    pub camera: &'a Camera,
    pub boxes: &'a Boxes,
    pub ui: &'a Ui,
}

/// Draws everything.
pub struct Renderer {
    pub chunks: Chunks,
    view: wgpu::Buffer,
    view_bindings: wgpu::BindGroup,
    blocks: BlockTextures,
    sky: wgpu::RenderPipeline,
    boxes: BoxPainter,
    ui: UiPainter,
    depth: wgpu::TextureView,
    aspect: f32,
}

impl Renderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        config: &wgpu::SurfaceConfiguration,
    ) -> Self {
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("view"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let view_bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("view"),
            layout: &view_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        let blocks = BlockTextures::new(device, queue);
        let sky = gpu::create_pipeline(
            device,
            PipelineOptions {
                label: "sky",
                source: concat!(
                    include_str!("shaders/view.wgsl"),
                    include_str!("shaders/sky.wgsl")
                )
                .into(),
                vertex: "full_screen",
                layouts: &[&view_layout],
                targets: &[Some(config.format.into())],
                // Only where nothing was drawn: the depth is still 0, infinitely far.
                depth: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Equal),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                ..Default::default()
            },
        );
        Self {
            chunks: Chunks::new(device, &[&view_layout, &blocks.layout], config.format),
            boxes: BoxPainter::new(device, &[&view_layout, &blocks.layout], config.format),
            ui: UiPainter::new(device, queue, &blocks, config.format),
            view,
            view_bindings,
            blocks,
            sky,
            depth: gpu::create_depth(device, config.width, config.height),
            aspect: config.width as f32 / config.height as f32,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, config: &wgpu::SurfaceConfiguration) {
        self.depth = gpu::create_depth(device, config.width, config.height);
        self.aspect = config.width as f32 / config.height as f32;
    }

    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        scene: &Scene,
    ) {
        let Scene { camera, boxes, ui } = scene;
        self.look_from(queue, camera);
        self.boxes.prepare(device, queue, boxes);
        self.ui.prepare(device, queue, ui);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("world"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Default::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    // Depth is reversed: 1 is close, 0 is infinitely far.
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &self.view_bindings, &[]);
        pass.set_bind_group(1, &self.blocks.bindings, &[]);
        self.chunks.draw(&mut pass);
        self.boxes.draw(&mut pass);
        pass.set_pipeline(&self.sky);
        pass.draw(0..3, 0..1);
        self.chunks.draw_water(&mut pass);
        drop(pass);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        self.ui.draw(&mut pass, &self.blocks);
    }

    fn look_from(&mut self, queue: &wgpu::Queue, camera: &Camera) {
        let corner = camera.chunk_corner();
        let chunk = (corner / CHUNK_SIZE as f64).as_ivec3();
        let to_screen = camera.matrix_for(corner, self.aspect);
        self.chunks.look_from(chunk, to_screen);
        let view = View {
            to_screen,
            from_screen: camera.matrix_for(camera.position, self.aspect).inverse(),
            camera: (camera.position - corner).as_vec3(),
            time: 0.0,
            camera_chunk: chunk,
            padding: 0,
        };
        queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
    }
}
