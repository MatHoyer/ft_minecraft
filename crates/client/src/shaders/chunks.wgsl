@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

const PLANT = 6u;
const WATER_SURFACE = 8u;
const LIGHTS = array(1.0, 0.4, 0.6, 0.6, 0.8, 0.8, 0.9);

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
    @location(1) uv_face_sky: vec4<u32>,
    @location(2) chunk: vec3<i32>,
) -> Corner {
    // Subtracting integers is exact, however far from the origin we are.
    let chunk_offset = vec3<f32>((chunk - view.camera_chunk) * CHUNK_SIZE);
    var position = chunk_offset + vec3<f32>(position_and_texture.xyz);
    if (uv_face_sky.z & WATER_SURFACE) != 0u {
        position.y -= 0.12;
    }
    var lights = LIGHTS;
    return Corner(
        view.to_screen * vec4(position, 1.0),
        vec2<f32>(uv_face_sky.xy),
        lights[uv_face_sky.z & 7u] * f32(uv_face_sky.w) / 255.0,
        position_and_texture.w,
    );
}

// Runs once per pixel: what color is it?
@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    let color = textureSample(block_textures, block_sampler, corner.uv, corner.texture);
    if color.a < 0.5 {
        discard;
    }
    return vec4(color.rgb * corner.light, 1.0);
}

@fragment
fn fragment_water(corner: Corner) -> @location(0) vec4<f32> {
    let color = textureSample(block_textures, block_sampler, corner.uv, corner.texture);
    return vec4(color.rgb * corner.light, 0.7);
}
