@group(1) @binding(0) var block_textures: texture_2d_array<f32>;
@group(1) @binding(1) var block_sampler: sampler;

/// In the same order as FACES in mesh.rs. Plants are lit like the ground.
const NORMALS = array(
    vec3(0.0, 1.0, 0.0),
    vec3(0.0, -1.0, 0.0),
    vec3(1.0, 0.0, 0.0),
    vec3(-1.0, 0.0, 0.0),
    vec3(0.0, 0.0, 1.0),
    vec3(0.0, 0.0, -1.0),
    vec3(0.0, 1.0, 0.0),
);

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) texture: u32,
    @location(2) @interpolate(flat) normal: vec3<f32>,
    @location(3) sky: f32,
    @location(4) lamp: f32,
}

/// What the lighting needs to know about each pixel.
struct Surface {
    /// And the light of torches.
    @location(0) color_and_lamp: vec4<f32>,
    /// The normal, squeezed between 0 and 1, and the light of the sky.
    @location(1) normal_and_sky: vec4<f32>,
}

// Runs once per corner: where is it on the screen?
@vertex
fn vertex(
    @location(0) position_and_texture: vec4<u32>,
    @location(1) uv_lamp_face_sky: vec4<u32>,
    @location(2) chunk: vec3<i32>,
) -> Corner {
    // Subtracting integers is exact, however far from the origin we are.
    let chunk_offset = vec3<f32>((chunk - view.camera_chunk) * CHUNK_SIZE);
    var position = chunk_offset + vec3<f32>(position_and_texture.xyz);
    // The surface of lava, see LOWERINGS in mesh.rs.
    position.y -= f32(uv_lamp_face_sky.x >> 2u) / 60.0;
    var normals = NORMALS;
    return Corner(
        view.to_screen * vec4(position, 1.0),
        vec2<f32>(vec2(uv_lamp_face_sky.x & 1u, (uv_lamp_face_sky.x >> 1u) & 1u)),
        // See Vertex in mesh.rs.
        position_and_texture.w | (uv_lamp_face_sky.z >> 3u) << 8u,
        normals[uv_lamp_face_sky.z & 7u],
        f32(uv_lamp_face_sky.w) / 255.0,
        f32(uv_lamp_face_sky.y) / 255.0,
    );
}

// Runs once per pixel: what is there?
@fragment
fn fragment(corner: Corner) -> Surface {
    let color = textureSample(block_textures, block_sampler, corner.uv, corner.texture);
    if color.a < 0.5 {
        discard;
    }
    return Surface(vec4(color.rgb, corner.lamp), vec4(corner.normal * 0.5 + 0.5, corner.sky));
}

/// Only the depth matters, but light goes through the holes in leaves.
@fragment
fn fragment_shadow(corner: Corner) {
    if textureSample(block_textures, block_sampler, corner.uv, corner.texture).a < 0.5 {
        discard;
    }
}
