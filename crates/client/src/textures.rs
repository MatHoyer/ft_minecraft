use glam::IVec3;
use wgpu::util::DeviceExt;
use world::Block;

use crate::gpu;

const SIZE: u32 = 16;
const MIP_LEVELS: u32 = SIZE.ilog2() + 1;

/// Each one is a layer of the texture array.
#[derive(Clone, Copy)]
pub enum Texture {
    GrassTop,
    GrassSide,
    Dirt,
    Stone,
    Sand,
    Snow,
}

impl Texture {
    const ALL: [Self; 6] = [
        Self::GrassTop,
        Self::GrassSide,
        Self::Dirt,
        Self::Stone,
        Self::Sand,
        Self::Snow,
    ];

    /// The texture of the side of `block` that faces `out`.
    pub fn of(block: Block, out: IVec3) -> Self {
        match block {
            Block::Grass if out == IVec3::Y => Self::GrassTop,
            Block::Grass if out == IVec3::NEG_Y => Self::Dirt,
            Block::Grass => Self::GrassSide,
            Block::Dirt => Self::Dirt,
            Block::Sand => Self::Sand,
            Block::Snow => Self::Snow,
            // Air has no faces, so its texture is never seen.
            Block::Stone | Block::Air => Self::Stone,
        }
    }

    fn color(self, row: u32) -> [u8; 3] {
        match self {
            Self::GrassTop => [80, 140, 50],
            Self::GrassSide if row < 4 => [80, 140, 50],
            Self::GrassSide | Self::Dirt => [118, 80, 50],
            Self::Stone => [110, 110, 110],
            Self::Sand => [205, 190, 135],
            Self::Snow => [220, 224, 224],
        }
    }
}

/// All block textures, ready to be used by shaders.
pub struct BlockTextures {
    pub layout: wgpu::BindGroupLayout,
    pub bindings: wgpu::BindGroup,
}

impl BlockTextures {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        // Up close, keep the pixels sharp for the blocky look.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let (layout, bindings) = gpu::bind_texture(
            device,
            "blocks",
            wgpu::TextureViewDimension::D2Array,
            &create_texture_array(device, queue),
            &sampler,
        );
        Self { layout, bindings }
    }
}

/// Pixels of varying brightness. Placeholder until real block textures.
fn create_texture_array(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let mut pixels: Vec<u8> = Vec::new();
    for texture in Texture::ALL {
        let mut image: Vec<[u8; 4]> = (0..SIZE * SIZE)
            .map(|i| {
                let shade = (i.wrapping_mul(2_654_435_761) >> 27) as u8;
                let [r, g, b] = texture.color(i / SIZE);
                [r + shade, g + shade, b + shade, 255]
            })
            .collect();
        pixels.extend(image.as_flattened());
        // Smaller and smaller copies, used far away. Without them the ground flickers.
        for size in (1..MIP_LEVELS).map(|level| SIZE >> level) {
            image = halve(&image, size as usize);
            pixels.extend(image.as_flattened());
        }
    }
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("blocks"),
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: Texture::ALL.len() as u32,
                },
                mip_level_count: MIP_LEVELS,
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
        .create_view(&Default::default())
}

/// Averages each square of 4 pixels. `size` is the width of the result.
fn halve(image: &[[u8; 4]], size: usize) -> Vec<[u8; 4]> {
    (0..size * size)
        .map(|i| {
            let corner = i / size * 2 * size * 2 + i % size * 2;
            let square = [0, 1, size * 2, size * 2 + 1].map(|offset| image[corner + offset]);
            std::array::from_fn(|channel| {
                (square
                    .iter()
                    .map(|pixel| pixel[channel] as u32)
                    .sum::<u32>()
                    / 4) as u8
            })
        })
        .collect()
}
