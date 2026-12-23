struct Corner {
    @builtin(position) position: vec4<f32>,
    /// Relative to the camera.
    @location(0) place: vec3<f32>,
    @location(1) sky: f32,
    @location(2) @interpolate(flat) is_top: u32,
    /// 0 for water. For stained glass, its place in TINTS, plus one.
    @location(3) @interpolate(flat) tint: u32,
    @location(4) uv: vec2<f32>,
    /// From the sky, and from lamps.
    @location(5) light: vec2<f32>,
}

@vertex
fn vertex(
    @location(0) position_and_texture: vec4<u32>,
    @location(1) uv_lamp_face_sky: vec4<u32>,
    @location(2) chunk: vec3<i32>,
) -> Corner {
    let chunk_offset = vec3<f32>((chunk - view.camera_chunk) * CHUNK_SIZE);
    var position = chunk_offset + vec3<f32>(position_and_texture.xyz);
    // See LOWERINGS in mesh.rs.
    position.y -= f32(uv_lamp_face_sky.x >> 2u) / 60.0;
    return Corner(
        view.to_screen * vec4(position, 1.0),
        position - view.camera,
        f32(max(uv_lamp_face_sky.w, uv_lamp_face_sky.y)) / 255.0,
        u32((uv_lamp_face_sky.z & 7u) == 0u),
        position_and_texture.w,
        vec2<f32>(vec2(uv_lamp_face_sky.x & 1u, uv_lamp_face_sky.x >> 1u & 1u)),
        vec2<f32>(uv_lamp_face_sky.wy) / 255.0,
    );
}

/// The slope of small waves. Repeats every chunk, to have no seam.
fn wave_normal(position: vec2<f32>) -> vec3<f32> {
    const TURN = 6.2832 / f32(CHUNK_SIZE);
    let a = position * TURN;
    let t = view.time;
    let slope = vec2(
        cos(a.x * 7.0 + a.y * 3.0 + t * 1.3) + 0.6 * cos(a.x * 13.0 - a.y * 9.0 - t * 2.1),
        cos(a.y * 8.0 - a.x * 2.0 + t * 1.1) + 0.6 * cos(a.y * 14.0 + a.x * 6.0 + t * 1.9),
    );
    return normalize(vec3(slope.x * 0.045, 1.0, slope.y * 0.045));
}

@fragment
fn fragment(corner: Corner) -> @location(0) vec4<f32> {
    let distance = length(corner.place);
    let direction = corner.place / distance;
    if corner.tint != 0u {
        // TINTS is written after this file, from the colors of wool.
        var tints = TINTS;
        let tint = pow(tints[corner.tint - 1u] / 255.0, vec3(2.2));
        let light = corner.light.x * day_or_night() + pow(corner.light.y, 1.8);
        let edges = min(corner.uv, 1.0 - corner.uv);
        let alpha = select(0.45, 0.85, min(edges.x, edges.y) < 1.0 / 16.0);
        return vec4(add_fog(tint * light, corner.place), mix(alpha, 1.0, fog_at(corner.place)));
    }
    // From below, only a shiny ceiling.
    if view.under_water != 0u {
        let color = add_fog(vec3(0.35, 0.55, 0.7) * corner.sky * day_or_night(), corner.place);
        return vec4(color, 0.55);
    }
    var normal = vec3(0.0, 1.0, 0.0);
    if corner.is_top != 0u {
        // Far waves would only flicker.
        let calm = smoothstep(20.0, 140.0, distance);
        let waves = wave_normal(corner.place.xz + view.camera.xz);
        normal = normalize(mix(waves, normal, calm));
    }
    // How much water is between the surface and what is behind?
    let behind = textureLoad(depths, vec2<i32>(corner.position.xy), 0);
    var thickness = 100.0;
    if behind > 0.0 {
        let size = vec2<f32>(textureDimensions(depths));
        let screen = (corner.position.xy / size * 2.0 - 1.0) * vec2(1.0, -1.0);
        thickness = length(position_at(screen, behind)) - distance;
    }
    let murk = 1.0 - exp(-thickness * 0.22);

    let sun = sun_light(corner.place, vec3(0.0, 1.0, 0.0));
    // The flatter we look at it, the more it reflects.
    let reflectance = 0.03 + 0.97 * pow(1.0 - max(dot(-direction, normal), 0.0), 5.0);
    let mirror = reflect(direction, normal);
    let reflected = sky_color(vec3(mirror.x, abs(mirror.y), mirror.z));
    let sparkle = pow(max(dot(mirror, view.light_direction), 0.0), 300.0) * 2.0 * sun
        * view.light_color.r;
    let body = vec3(0.02, 0.14, 0.24) * (0.55 + 0.45 * sun) * corner.sky * day_or_night();

    let alpha = clamp(max(murk * 0.94, reflectance) + sparkle, 0.0, 1.0);
    let color = mix(body, reflected * corner.sky, reflectance) + sparkle;
    let fog = fog_at(corner.place);
    return vec4(add_fog(color, corner.place), mix(alpha, 1.0, fog));
}
