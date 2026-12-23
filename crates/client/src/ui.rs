use glam::IVec3;
use wgpu::util::DeviceExt;
use world::Block;

use crate::{
    font,
    gpu::{self, PipelineOptions, Resource},
    textures::{BlockTextures, block_layer},
};

const FONT: u32 = 0xffff;
pub const WHITE: [u8; 4] = [255; 4];

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Vertex {
    position: [f32; 2],
    uv: [f32; 2],
    color: [u8; 4],
    texture: u32,
}

/// What to draw over the world this frame. Sizes are in "big pixels", which
/// cover several screen pixels, from the top left.
pub struct Ui {
    pub width: f32,
    pub height: f32,
    scale: f32,
    vertices: Vec<Vertex>,
}

impl Ui {
    pub fn new(screen_width: u32, screen_height: u32) -> Self {
        let scale = (screen_height / 360).max(1) as f32;
        Self {
            width: screen_width as f32 / scale,
            height: screen_height as f32 / scale,
            scale,
            vertices: Vec::new(),
        }
    }

    /// Where everything is, from -1 to 1.
    #[cfg(test)]
    pub fn corners(&self) -> impl Iterator<Item = [f32; 2]> {
        self.vertices.iter().map(|vertex| vertex.position)
    }

    /// From screen pixels to big ones.
    pub fn to_big_pixels(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x / self.scale, y / self.scale)
    }

    pub fn rectangle(&mut self, x: f32, y: f32, width: f32, height: f32, color: [u8; 4]) {
        // The middle of the full cell, so that its neighbours never leak in.
        let u = (font::FULL_CELL as f32 + 0.5) / font::CELLS as f32;
        self.quad([x, y, width, height], [u, 0.5, u, 0.5], color, FONT);
    }

    /// White text on a dark background. Returns its width.
    pub fn label(&mut self, x: f32, y: f32, text: &str) -> f32 {
        let width = text_width(text) + 3.0;
        self.rectangle(
            x,
            y,
            width,
            font::LETTER_HEIGHT as f32 + 2.0,
            [0, 0, 0, 110],
        );
        self.text(x + 2.0, y + 1.0, text, WHITE);
        width
    }

    pub fn text(&mut self, x: f32, y: f32, text: &str, color: [u8; 4]) {
        let (width, height) = (font::LETTER_WIDTH as f32, font::LETTER_HEIGHT as f32);
        for (i, letter) in text.chars().enumerate() {
            let cell = font::cell(letter) as f32;
            let uv = [
                cell / font::CELLS as f32,
                0.0,
                (cell + 1.0) / font::CELLS as f32,
                1.0,
            ];
            self.quad([x + i as f32 * width, y, width, height], uv, color, FONT);
        }
    }

    /// The image of a block.
    pub fn icon(&mut self, x: f32, y: f32, size: f32, block: Block) {
        let layer = block_layer(block, IVec3::Z) as u32;
        self.quad([x, y, size, size], [0.0, 0.0, 1.0, 1.0], WHITE, layer);
    }

    /// Any layer of the block images, or a part of it.
    pub fn image(&mut self, place: [f32; 4], part: [f32; 4], layer: u16) {
        self.quad(place, part, WHITE, layer as u32);
    }

    fn quad(
        &mut self,
        [x, y, width, height]: [f32; 4],
        [left, top, right, bottom]: [f32; 4],
        color: [u8; 4],
        texture: u32,
    ) {
        let corner = |right_side: bool, bottom_side: bool| {
            let x = if right_side { x + width } else { x };
            let y = if bottom_side { y + height } else { y };
            Vertex {
                position: [x / self.width * 2.0 - 1.0, 1.0 - y / self.height * 2.0],
                uv: [
                    if right_side { right } else { left },
                    if bottom_side { bottom } else { top },
                ],
                color,
                texture,
            }
        };
        let [a, b, c, d] = [
            corner(false, true),
            corner(true, true),
            corner(true, false),
            corner(false, false),
        ];
        self.vertices.extend([a, b, c, a, c, d]);
    }
}

pub fn text_width(text: &str) -> f32 {
    text.chars().count() as f32 * font::LETTER_WIDTH as f32
}

/// Draws a [`Ui`] on the graphics card.
pub struct UiPainter {
    pipeline: wgpu::RenderPipeline,
    font: wgpu::BindGroup,
    /// Reused every frame, replaced by a bigger one when needed.
    vertices: wgpu::Buffer,
    count: u32,
}

impl UiPainter {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        blocks: &BlockTextures,
        format: wgpu::TextureFormat,
    ) -> Self {
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("font"),
                size: wgpu::Extent3d {
                    width: font::CELLS * font::LETTER_WIDTH,
                    height: font::LETTER_HEIGHT,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            Default::default(),
            &font::image(),
        );
        let texture = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&Default::default());
        let resources = [Resource::Texture(&texture), Resource::Sampler(&sampler)];
        let (layout, font) = gpu::bind(device, "font", &resources);
        let pipeline = gpu::create_pipeline(
            device,
            PipelineOptions {
                label: "ui",
                source: include_str!("shaders/ui.wgsl").into(),
                layouts: &[&layout, &blocks.layout],
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Unorm8x4, 3 => Uint32
                    ],
                })],
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                ..Default::default()
            },
        );
        Self {
            pipeline,
            font,
            vertices: gpu::create_vertex_buffer(device, 64 * 1024),
            count: 0,
        }
    }

    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, ui: &Ui) {
        let bytes = bytemuck::cast_slice(&ui.vertices);
        gpu::refill(device, queue, &mut self.vertices, bytes);
        self.count = ui.vertices.len() as u32;
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass, blocks: &BlockTextures) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.font, &[]);
        pass.set_bind_group(1, &blocks.bindings, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..self.count, 0..1);
    }
}
