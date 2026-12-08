// Samples in0 at the coordinates in1 holds at this texel (R across, G down, 0..1, wrapping),
// times the tiles, plus the offset. in1 is read per texel, never blended (see image.wgsl).
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let c = load1(px).rg;
    let q = c * vec2<f32>(P(0u), P(1u)) + vec2<f32>(P(2u), P(3u));
    return sample0(fract(q));
}
