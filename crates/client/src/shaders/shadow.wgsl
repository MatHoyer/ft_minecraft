// Added after view.wgsl and the bindings of the shaders that need shadows.

/// Half the width of what each shadow map covers, in blocks.
const SHADOW_SIZES = array(36.0, 200.0);

/// 1 in the sun, 0 in the shadow. `position` is relative to the camera.
fn sun_light(position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let distance = length(position);
    var sizes = SHADOW_SIZES;
    let cascade = select(1, 0, distance < sizes[0] * 0.9);
    let pixel = 1.0 / f32(textureDimensions(shadow_maps).x);
    let texel = 2.0 * sizes[cascade] * pixel;
    // Starting a bit outside of the surface, so that it doesn't shadow itself.
    let start = view.camera + position + normal * texel * 1.8;
    let place = view.to_shadow[cascade] * vec4(start, 1.0);
    let uv = place.xy * vec2(0.5, -0.5) + 0.5;
    var light = 0.0;
    // Averaging several places makes the border soft.
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let there = uv + vec2<f32>(vec2(x, y)) * pixel;
            light += textureSampleCompareLevel(
                shadow_maps, shadow_sampler, there, cascade, place.z + 0.0004
            );
        }
    }
    return mix(light / 9.0, 1.0, smoothstep(sizes[1] * 0.8, sizes[1] * 0.95, distance));
}
