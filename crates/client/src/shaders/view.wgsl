// Added in front of every shader that draws the world.

const CHUNK_SIZE = 32;

struct View {
    /// For positions relative to the chunk the camera is in.
    to_screen: mat4x4<f32>,
    /// From the screen to positions relative to the camera.
    from_screen: mat4x4<f32>,
    /// Of the camera, inside its chunk.
    camera: vec3<f32>,
    time: f32,
    camera_chunk: vec3<i32>,
}

const SUN_DIRECTION = vec3(0.48, 0.72, 0.5);

@group(0) @binding(0) var<uniform> view: View;

struct FullScreen {
    @builtin(position) position: vec4<f32>,
    @location(0) screen: vec2<f32>,
}

/// One triangle big enough to cover the whole screen.
@vertex
fn full_screen(@builtin(vertex_index) index: u32) -> FullScreen {
    let screen = vec2(f32(index & 1u) * 4.0 - 1.0, f32(index >> 1u) * 4.0 - 1.0);
    return FullScreen(vec4(screen, 0.0, 1.0), screen);
}

fn sky_color(direction: vec3<f32>) -> vec3<f32> {
    let horizon = vec3(0.55, 0.72, 0.9);
    let zenith = vec3(0.1, 0.27, 0.65);
    let sky = mix(horizon, zenith, pow(max(direction.y, 0.0), 0.6));
    let toward_sun = max(dot(direction, normalize(SUN_DIRECTION)), 0.0);
    let glow = pow(toward_sun, 32.0) * 0.25;
    let disk = smoothstep(0.9990, 0.9994, toward_sun);
    return sky + vec3(1.0, 0.8, 0.5) * glow + vec3(1.0, 0.95, 0.8) * disk;
}
