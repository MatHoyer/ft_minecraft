// Added in front of every shader that draws the world.
//
// Positions are relative to the corner of the chunk the camera is in, unless
// told otherwise: the graphics card only has f32, which would be too coarse
// far from the center of the world.

const CHUNK_SIZE = 32;

struct View {
    to_screen: mat4x4<f32>,
    /// To positions relative to the camera.
    from_screen: mat4x4<f32>,
    /// To each shadow map, the closest first.
    to_shadow: array<mat4x4<f32>, 2>,
    camera: vec3<f32>,
    time: f32,
    camera_chunk: vec3<i32>,
    under_water: u32,
    /// Position of the camera in the sky's grid of clouds.
    cloud_grid: vec2<f32>,
    /// Height of the camera in the world.
    altitude: f32,
    /// 0 at night, 1 during the day.
    daylight: f32,
    /// Toward the sun or the moon, whichever is up.
    light_direction: vec3<f32>,
    /// 1 when the sun crosses the horizon.
    glow: f32,
    light_color: vec3<f32>,
    sun: vec3<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

const WATER_COLOR = vec3(0.015, 0.09, 0.2);
/// Everything is hidden by the fog before the last chunks.
const FOG_START = 190.0;
const FOG_END = 285.0;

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

/// Relative to the camera.
fn position_at(screen: vec2<f32>, depth: f32) -> vec3<f32> {
    let position = view.from_screen * vec4(screen, depth, 1.0);
    return position.xyz / position.w;
}

fn sky_color(direction: vec3<f32>) -> vec3<f32> {
    let horizon = mix(vec3(0.012, 0.02, 0.045), vec3(0.55, 0.72, 0.9), view.daylight);
    let zenith = mix(vec3(0.002, 0.004, 0.013), vec3(0.1, 0.27, 0.65), view.daylight);
    let toward_sun = max(dot(direction, view.sun), 0.0);
    let height = pow(max(direction.y, 0.0), 0.6);
    // The sky is orange around a low sun.
    let evening = view.glow * pow(toward_sun, 3.0) * exp(-max(direction.y, 0.0) * 5.0);
    let sky = mix(mix(horizon, zenith, height), vec3(0.95, 0.42, 0.16), evening * 0.8);
    return sky + vec3(1.0, 0.8, 0.5) * pow(toward_sun, 32.0) * 0.25 * view.daylight;
}

/// For colors that don't come from the sky.
fn day_or_night() -> f32 {
    return mix(0.06, 1.0, view.daylight);
}

/// Hides what is far, or everything soon when under water.
fn add_fog(color: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    if view.under_water != 0u {
        let visible = exp(-length(position) * 0.07);
        return mix(WATER_COLOR * day_or_night(), color * vec3(0.45, 0.75, 1.0), visible);
    }
    let fog = smoothstep(FOG_START, FOG_END, length(position.xz));
    return mix(color, sky_color(normalize(position)), fog);
}
