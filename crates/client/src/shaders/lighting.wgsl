const LAMP_COLOR = vec3(1.0, 0.72, 0.42);
const AMBIENT_COLOR = vec3(0.36, 0.43, 0.54);
const NIGHT_COLOR = vec3(0.03, 0.042, 0.075);
/// Never less than this, even in caves.
const CAVE_COLOR = vec3(0.02, 0.024, 0.03);
/// The Nether and the End shine a bit by themselves.
const NETHER_COLOR = vec3(0.5, 0.34, 0.27);
const END_COLOR = vec3(0.26, 0.24, 0.32);
const NIGHT_VISION_COLOR = vec3(0.62, 0.64, 0.7);

@fragment
fn fragment(in: FullScreen) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    let depth = textureLoad(depths, pixel, 0);
    let direction = normalize(position_at(in.screen, 1.0));
    var color: vec3<f32>;
    var distance = 100000.0;
    if depth == 0.0 && view.realm != 0u {
        color = sky_color(direction);
    } else if depth == 0.0 {
        // Nothing there: the sky.
        let sun = smoothstep(0.9990, 0.9994, dot(direction, view.sun));
        let moon_direction = vec3(-view.sun.xy, view.sun.z);
        let moon = smoothstep(0.9992, 0.9995, dot(direction, moon_direction));
        let night = 1.0 - view.daylight;
        // The clouds hide them.
        let visible = 1.0 - smoothstep(0.0, 0.6, view.gloom);
        color = sky_color(direction) + vec3(1.0, 0.95, 0.8) * sun * visible;
        color += vec3(0.7, 0.75, 0.85) * moon * night * visible;
        if night > 0.0 && direction.y > 0.0 {
            color += star(direction) * pow(night, 4.0) * smoothstep(0.0, 0.25, direction.y) * visible;
        }
        if view.under_water != 0u {
            color = WATER_COLOR * day_or_night();
        }
    } else {
        let position = position_at(in.screen, depth);
        distance = length(position);
        let surface = textureLoad(normals, pixel, 0);
        let normal = normalize(surface.xyz * 2.0 - 1.0);
        let sky = surface.w;
        let facing = max(dot(normal, view.light_direction), 0.0);
        var sun = 0.0;
        if facing > 0.0 && sky > 0.1 {
            // Shadows stop somewhere far: there, only the sky's light tells.
            sun = facing * sun_light(position, normal) * smoothstep(0.1, 0.6, sky);
        }
        let open = textureLoad(occlusion, pixel, 0).r;
        var darkest = array(CAVE_COLOR, NETHER_COLOR, END_COLOR);
        let above = (mix(NIGHT_COLOR, AMBIENT_COLOR, view.daylight) * (1.0 - 0.25 * view.gloom)
            + vec3(0.2, 0.22, 0.28) * view.flash) * sky;
        let least = max(darkest[view.realm], NIGHT_VISION_COLOR * view.night_vision);
        let ambient = max(above, least) * open;
        let color_and_lamp = textureLoad(colors, pixel, 0);
        // Torches barely show in daylight.
        let lamp = 1.3 * pow(color_and_lamp.a, 1.8) * open * (1.0 - 0.8 * sky * view.daylight);
        // The faces toward the sky get a bit more of it.
        let light = ambient * (0.85 + 0.15 * normal.y) + view.light_color * sun
            + LAMP_COLOR * lamp;
        color = add_fog(color_and_lamp.rgb * light, position);
    }
    if view.under_water == 0u && view.realm == 0u {
        let clouds = cloud_color(direction, distance);
        color = mix(color, clouds.rgb, clouds.a);
    }
    return vec4(color, 1.0);
}

/// A few of the small squares of the sky shine.
fn star(direction: vec3<f32>) -> f32 {
    let cell = vec2<i32>(floor(direction.xz / (1.0 + direction.y) * 260.0));
    let luck = cloud_random(cell, 4096);
    return select(0.0, (luck - 0.997) * 250.0, luck > 0.997);
}

const CLOUD_BOTTOM = 196.0;
const CLOUD_TOP = 202.0;
/// Width of a block of cloud.
const CLOUD_CELL = 12.0;
/// The clouds repeat after this many cells. Same value in renderer.rs.
const CLOUD_PERIOD = 256;
const CLOUD_DISTANCE = 900.0;

fn cloud_random(cell: vec2<i32>, size: i32) -> f32 {
    let wrapped = vec2<u32>(((cell % size) + size) % size);
    var h = (wrapped.x * 0x9e3779b1u) ^ (wrapped.y * 0x85ebca77u) ^ u32(size);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    return f32(h ^ (h >> 15u)) / 4294967296.0;
}

fn is_cloud(cell: vec2<i32>) -> bool {
    // Big shapes made of 8 cells, with irregular borders.
    let place = vec2<f32>(cell) / 8.0;
    let corner = vec2<i32>(floor(place));
    let part = smoothstep(vec2(0.0), vec2(1.0), fract(place));
    let period = CLOUD_PERIOD / 8;
    let near = mix(cloud_random(corner, period), cloud_random(corner + vec2(1, 0), period), part.x);
    let far = mix(
        cloud_random(corner + vec2(0, 1), period), cloud_random(corner + vec2(1, 1), period), part.x
    );
    return mix(near, far, part.y) + cloud_random(cell, CLOUD_PERIOD) * 0.22 > 0.7 - 0.4 * view.gloom;
}

/// Follows the ray through the layer of clouds, one cell at a time.
fn cloud_color(direction: vec3<f32>, max_distance: f32) -> vec4<f32> {
    let to_bottom = (CLOUD_BOTTOM - view.altitude) / direction.y;
    let to_top = (CLOUD_TOP - view.altitude) / direction.y;
    let enter = max(min(to_bottom, to_top), 0.0);
    let leave = min(max(to_bottom, to_top), min(max_distance, CLOUD_DISTANCE));
    if enter >= leave {
        return vec4(0.0);
    }
    let speed = direction.xz / CLOUD_CELL;
    let start = view.cloud_grid + speed * enter;
    var cell = vec2<i32>(floor(start));
    let step = vec2<i32>(sign(speed));
    let per_cell = abs(1.0 / speed);
    let left = select(fract(start), 1.0 - fract(start), speed > vec2(0.0));
    var next = enter + left * per_cell;
    var distance = enter;
    // The faces seen from below are darker, from the side in between.
    var light = select(1.0, 0.8, direction.y > 0.0);
    for (var i = 0; i < 40 && distance < leave; i++) {
        if is_cloud(cell) {
            let fade = 1.0 - smoothstep(CLOUD_DISTANCE * 0.4, CLOUD_DISTANCE, distance);
            return vec4(vec3(light) * day_or_night(), 0.82 * fade);
        }
        if next.x < next.y {
            distance = next.x;
            next.x += per_cell.x;
            cell.x += step.x;
            light = 0.92;
        } else {
            distance = next.y;
            next.y += per_cell.y;
            cell.y += step.y;
            light = 0.88;
        }
    }
    return vec4(0.0);
}
