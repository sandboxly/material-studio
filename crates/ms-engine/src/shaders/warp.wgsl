fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    // Slope measured over a fixed fraction of the texture, independent of resolution.
    let s = max(i32(u.size.x / 256.0), 1);
    let dx = load1(px + vec2<i32>(s, 0)).r - load1(px - vec2<i32>(s, 0)).r;
    let dy = load1(px + vec2<i32>(0, s)).r - load1(px - vec2<i32>(0, s)).r;
    let span = 2.0 * f32(s) / u.size.x;
    let slope = vec2<f32>(dx, dy) / span;
    return sample0(uv - slope * P(0u) * 0.05);
}
