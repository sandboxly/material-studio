// fract(v * count + offset): a sawtooth that rises across each band, then drops back to 0.
// The drop is box-filtered over the pixel's footprint, so fine bands stay smooth instead of
// stair-stepped. F is the integral of fract.
fn F(x: f32) -> f32 { let f = fract(x); return floor(x) * 0.5 + f * f * 0.5; }

// Change in band units towards a neighbour. Whole bands are removed, so an input that tiles
// through a jump, such as a linear gradient with an integer count, has no seam.
fn step_to(v: f32, n: vec2<i32>) -> f32 {
    let d = (load0(n).r - v) * P(0u);
    return d - round(d);
}

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let raw = load0(px).r;
    let v = raw * P(0u) + P(1u);
    let wx = 0.5 * (abs(step_to(raw, px + vec2<i32>(1, 0))) + abs(step_to(raw, px - vec2<i32>(1, 0))));
    let wy = 0.5 * (abs(step_to(raw, px + vec2<i32>(0, 1))) + abs(step_to(raw, px - vec2<i32>(0, 1))));
    let w = min(length(vec2<f32>(wx, wy)), 1.0);
    if (w < 1e-4) { return gray(fract(v)); }
    return gray(clamp((F(v + 0.5 * w) - F(v - 0.5 * w)) / w, 0.0, 1.0));
}
