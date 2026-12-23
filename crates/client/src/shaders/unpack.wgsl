// The corners of chunks, see Vertex in mesh.rs.

/// Directions of the texture's right and up, for each face.
const RIGHTS = array(
    vec3(1.0, 0.0, 0.0),
    vec3(1.0, 0.0, 0.0),
    vec3(0.0, 0.0, -1.0),
    vec3(0.0, 0.0, 1.0),
    vec3(1.0, 0.0, 0.0),
    vec3(-1.0, 0.0, 0.0),
);
const UPS = array(
    vec3(0.0, 0.0, -1.0),
    vec3(0.0, 0.0, 1.0),
    vec3(0.0, 1.0, 0.0),
    vec3(0.0, 1.0, 0.0),
    vec3(0.0, 1.0, 0.0),
    vec3(0.0, 1.0, 0.0),
);

struct Unpacked {
    /// In the chunk.
    inside: vec3<f32>,
    uv: vec2<f32>,
}

fn unpack(position_and_texture: vec4<u32>, uv_lamp_face_sky: vec4<u32>) -> Unpacked {
    let packed_uv = uv_lamp_face_sky.x;
    let face = uv_lamp_face_sky.z & 7u;
    var inside = vec3<f32>(position_and_texture.xyz);
    if (uv_lamp_face_sky.z & 128u) != 0u {
        // Between two blocks, see SHAPED in mesh.rs.
        let high = (vec3(packed_uv) >> vec3(0u, 2u, 4u)) & vec3(3u);
        let sixteenths = (position_and_texture.xyz >> vec3(6u)) | (high << vec3(2u));
        inside = vec3<f32>(position_and_texture.xyz & vec3(63u)) + vec3<f32>(sixteenths) / 16.0;
        var rights = RIGHTS;
        var ups = UPS;
        return Unpacked(inside, vec2(dot(inside, rights[face]), -dot(inside, ups[face])));
    }
    // The surface of liquids, see LOWERINGS in mesh.rs.
    inside.y -= f32(packed_uv >> 2u) / 60.0;
    return Unpacked(inside, vec2<f32>(vec2(packed_uv & 1u, (packed_uv >> 1u) & 1u)));
}
