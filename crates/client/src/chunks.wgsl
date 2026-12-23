const CHUNK_SIZE = 32;

struct View {
    /// For positions relative to the chunk the camera is in.
    to_screen: mat4x4<f32>,
    camera_chunk: vec3<i32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var block_textures: texture_2d_array<f32>;
@group(0) @binding(2) var block_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) light: f32,
    @location(2) @interpolate(flat) texture: u32,
}

// Runs once per corner: where is it on the screen?
@vertex
fn vertex(
    @location(0) position_and_texture: vec4<u32>,
    @location(1) uv_and_light: vec4<f32>,
    @location(2) chunk: vec3<i32>,
) -> Corner {
    // Subtracting integers is exact, however far from the origin we are.
    let chunk_offset = vec3<f32>((chunk - view.camera_chunk) * CHUNK_SIZE);
    let position = chunk_offset + vec3<f32>(position_and_texture.xyz);
    return Corner(
        view.to_screen * vec4(position, 1.0),
        uv_and_light.xy,
        uv_and_light.z,
        position_and_texture.w,
    );
}

// Runs once per pixel: what color is it?
@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    let color = textureSample(block_textures, block_sampler, corner.uv, corner.texture).rgb;
    return vec4(color * corner.light, 1.0);
}
