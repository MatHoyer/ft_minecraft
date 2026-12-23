@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) @interpolate(flat) texture: u32,
}

@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) texture: u32,
    @location(4) tint_and_sky: vec4<f32>,
) -> Corner {
    let light = (0.7 + 0.3 * dot(normal, normalize(SUN_DIRECTION))) * tint_and_sky.w;
    return Corner(view.to_screen * vec4(position, 1.0), uv, tint_and_sky.rgb * light, texture);
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    let color = textureSample(block_textures, block_sampler, corner.uv, corner.texture);
    if color.a < 0.5 {
        discard;
    }
    return vec4(color.rgb * corner.color, 1.0);
}
