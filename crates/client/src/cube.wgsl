@group(0) @binding(0) var<uniform> to_screen: mat4x4<f32>;
@group(0) @binding(1) var block_texture: texture_2d<f32>;
@group(0) @binding(2) var block_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
}

// Runs once per corner: where is it on the screen?
@vertex
fn vertex(
    @location(0) position: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) light: f32,
) -> Corner {
    return Corner(to_screen * vec4(position, 1.0), uv, light);
}

// Runs once per pixel: what color is it?
@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    let color = textureSample(block_texture, block_sampler, corner.uv).rgb;
    return vec4(color * corner.light, 1.0);
}
