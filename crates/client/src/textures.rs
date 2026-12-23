use glam::IVec3;
use wgpu::util::DeviceExt;
use world::Block;

const SIZE: u32 = 16;

/// Each one is a layer of the texture array.
#[derive(Clone, Copy)]
pub enum Texture {
    GrassTop,
    GrassSide,
    Dirt,
    Stone,
}

impl Texture {
    const ALL: [Self; 4] = [Self::GrassTop, Self::GrassSide, Self::Dirt, Self::Stone];

    /// The texture of the side of `block` that faces `out`.
    pub fn of(block: Block, out: IVec3) -> Self {
        match block {
            Block::Grass if out == IVec3::Y => Self::GrassTop,
            Block::Grass if out == IVec3::NEG_Y => Self::Dirt,
            Block::Grass => Self::GrassSide,
            Block::Dirt => Self::Dirt,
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
        }
    }
}

/// Pixels of varying brightness. Placeholder until real block textures.
pub fn create_texture_array(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let pixels: Vec<u8> = Texture::ALL
        .into_iter()
        .flat_map(|texture| {
            (0..SIZE * SIZE).flat_map(move |i| {
                let shade = (i.wrapping_mul(2_654_435_761) >> 27) as u8;
                let [r, g, b] = texture.color(i / SIZE);
                [r + shade, g + shade, b + shade, 255]
            })
        })
        .collect();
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
        .create_view(&Default::default())
}
