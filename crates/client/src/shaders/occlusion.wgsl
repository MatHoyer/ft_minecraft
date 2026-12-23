// Screen space ambient occlusion: corners and creases get less light from the
// sky. For each pixel, looks at points around it: how many are inside something?

@group(1) @binding(0) var depths: texture_depth_2d;
@group(1) @binding(1) var normals: texture_2d<f32>;

const SAMPLES = 12;
/// In blocks.
const RADIUS = 1.1;
/// Too small to be seen further than this.
const MAX_DISTANCE = 90.0;

@fragment
fn fragment(in: FullScreen) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    let depth = textureLoad(depths, pixel, 0);
    if depth == 0.0 {
        return vec4(1.0);
    }
    let position = position_at(in.screen, depth);
    let distance = length(position);
    if distance > MAX_DISTANCE {
        return vec4(1.0);
    }
    let normal = textureLoad(normals, pixel, 0).xyz * 2.0 - 1.0;
    let size = vec2<f32>(textureDimensions(depths));

    // Each pixel of a 4x4 square turns the points differently. The blur that
    // follows averages the square.
    let turn = f32((pixel.x & 3) * 4 + (pixel.y & 3)) / 16.0 * 6.2832;
    var hidden = 0.0;
    for (var i = 0; i < SAMPLES; i++) {
        // Points on a ball, spread evenly by the golden angle, then pushed to
        // the side of the surface we can see.
        let part = (f32(i) + 0.5) / f32(SAMPLES);
        let height = 1.0 - 2.0 * part;
        let angle = f32(i) * 2.39996 + turn;
        let ring = sqrt(1.0 - height * height);
        let ball = vec3(cos(angle) * ring, height, sin(angle) * ring);
        let direction = normalize(ball + normal * 1.05);
        let point = position + normal * 0.02 + direction * RADIUS * mix(0.15, 1.0, fract(part * 7.0));

        let projected = view.to_screen * vec4(point + view.camera, 1.0);
        let screen = projected.xy / projected.w;
        if projected.w <= 0.0 || any(abs(screen) >= vec2(1.0)) {
            continue;
        }
        let there = vec2<i32>((screen * vec2(0.5, -0.5) + 0.5) * size);
        let found = textureLoad(depths, there, 0);
        // Depth is reversed: bigger is closer.
        if found > projected.z / projected.w {
            // Something far in front is not touching us.
            let gap = length(point) - length(position_at(screen, found));
            hidden += smoothstep(RADIUS * 2.0, RADIUS * 0.5, gap);
        }
    }
    let light = 1.0 - hidden / f32(SAMPLES);
    let fade = smoothstep(MAX_DISTANCE * 0.6, MAX_DISTANCE, distance);
    return vec4(mix(pow(light, 1.6), 1.0, fade));
}
