@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    /// The layer, and the light of torches in the next 8 bits.
    @location(1) @interpolate(flat) texture: u32,
    @location(2) normal: vec3<f32>,
    @location(3) tint_and_sky: vec4<f32>,
}

/// The same as in chunks.wgsl.
struct Surface {
    @location(0) color_and_lamp: vec4<f32>,
    @location(1) normal_and_sky: vec4<f32>,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) texture: u32,
    @location(4) tint_and_sky: vec4<f32>,
) -> Corner {
    return Corner(view.to_screen * vec4(position, 1.0), uv, texture, normal, tint_and_sky);
}

@fragment
fn fragment(corner: Corner) -> Surface {
    let color = textureSample(block_textures, block_sampler, corner.uv, corner.texture & 0xffffu);
    if color.a < 0.5 {
        discard;
    }
    return Surface(
        vec4(color.rgb * corner.tint_and_sky.rgb, f32(corner.texture >> 16u) / 255.0),
        vec4(normalize(corner.normal) * 0.5 + 0.5, corner.tint_and_sky.w),
    );
}

@fragment
fn fragment_shadow(corner: Corner) {
    if textureSample(block_textures, block_sampler, corner.uv, corner.texture & 0xffffu).a < 0.5 {
        discard;
    }
}
