// Averages the 4x4 square of pixels around each one, but only those at about the
// same distance: the shadow of a near object must not spread on the background.

@group(1) @binding(0) var occlusion: texture_2d<f32>;
@group(1) @binding(1) var depths: texture_depth_2d;

@fragment
fn fragment(in: FullScreen) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.position.xy);
    let last = vec2<i32>(textureDimensions(depths)) - 1;
    let depth = textureLoad(depths, pixel, 0);
    var sum = 0.0;
    var total = 0.0001;
    for (var x = -2; x < 2; x++) {
        for (var y = -2; y < 2; y++) {
            let there = clamp(pixel + vec2(x, y), vec2(0), last);
            let difference = abs(textureLoad(depths, there, 0) - depth) / max(depth, 0.00001);
            let weight = select(0.0, 1.0, difference < 0.06);
            sum += textureLoad(occlusion, there, 0).r * weight;
            total += weight;
        }
    }
    return vec4(sum / total);
}
