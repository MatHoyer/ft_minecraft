@group(0) @binding(0) var font: texture_2d<f32>;
@group(0) @binding(1) var font_sampler: sampler;
@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

/// Drawn with the font instead of a block texture.
const FONT = 0xffffu;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) texture: u32,
}

@vertex
fn vertex(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) texture: u32,
) -> Corner {
    return Corner(vec4(position, 0.0, 1.0), uv, color, texture);
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    let letter = textureSampleLevel(font, font_sampler, corner.uv, 0.0).r;
    let block = textureSampleLevel(block_textures, block_sampler, corner.uv, corner.texture, 0.0);
    if corner.texture == FONT {
        return vec4(corner.color.rgb, corner.color.a * letter);
    }
    return block * corner.color;
}
