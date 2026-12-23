@fragment
fn fragment(in: FullScreen) -> @location(0) vec4<f32> {
    let near_point = view.from_screen * vec4(in.screen, 1.0, 1.0);
    return vec4(sky_color(normalize(near_point.xyz / near_point.w)), 1.0);
}
