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
    /// 0 for the overworld, 1 for the Nether, 2 for the End.
    realm: u32,
    sun: vec3<f32>,
    /// Nothing is dark with 1.
    night_vision: f32,
    /// How bad the weather is, and the light of lightning, up to 1.
    gloom: f32,
    flash: f32,
}

@group(0) @binding(0) var<uniform> view: View;

const WATER_COLOR = vec3(0.015, 0.09, 0.2);
/// Everything is hidden by the fog before the last chunks.
const FOG_START = 190.0;
const FOG_END = 285.0;
/// The air of the Nether is thick.
const NETHER_FOG_START = 30.0;
const NETHER_FOG_END = 150.0;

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
    if view.realm == 1u {
        return vec3(0.1, 0.016, 0.012);
    }
    if view.realm == 2u {
        return vec3(0.022, 0.014, 0.034);
    }
    let horizon = mix(vec3(0.012, 0.02, 0.045), vec3(0.55, 0.72, 0.9), view.daylight);
    let zenith = mix(vec3(0.002, 0.004, 0.013), vec3(0.1, 0.27, 0.65), view.daylight);
    let toward_sun = max(dot(direction, view.sun), 0.0);
    let height = pow(max(direction.y, 0.0), 0.6);
    // The sky is orange around a low sun.
    let evening = view.glow * pow(toward_sun, 3.0) * exp(-max(direction.y, 0.0) * 5.0);
    let sky = mix(mix(horizon, zenith, height), vec3(0.95, 0.42, 0.16), evening * 0.8);
    let bright = sky + vec3(1.0, 0.8, 0.5) * pow(toward_sun, 32.0) * 0.25 * view.daylight;
    let gray = mix(vec3(0.008, 0.01, 0.016), vec3(0.3, 0.34, 0.39), view.daylight);
    let covered = gray * (1.0 - 0.45 * smoothstep(0.7, 1.0, view.gloom)) * (1.0 - 0.25 * height);
    return mix(bright, covered, smoothstep(0.0, 0.7, view.gloom)) + vec3(0.2, 0.22, 0.28) * view.flash;
}

/// For colors that don't come from the sky.
fn day_or_night() -> f32 {
    if view.realm != 0u {
        return 0.6;
    }
    return mix(0.06, 1.0, view.daylight) * (1.0 - 0.5 * view.gloom) + 0.2 * view.flash;
}

/// From 0, close, to 1.
fn fog_at(position: vec3<f32>) -> f32 {
    if view.realm == 1u {
        return smoothstep(NETHER_FOG_START, NETHER_FOG_END, length(position));
    }
    let closer = 1.0 - 0.4 * view.gloom;
    return smoothstep(FOG_START * closer * closer, FOG_END * closer, length(position.xz));
}

/// Hides what is far, or everything soon when under water.
fn add_fog(color: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    if view.under_water != 0u {
        let visible = exp(-length(position) * 0.07);
        return mix(WATER_COLOR * day_or_night(), color * vec3(0.45, 0.75, 1.0), visible);
    }
    return mix(color, sky_color(normalize(position)), fog_at(position));
}
