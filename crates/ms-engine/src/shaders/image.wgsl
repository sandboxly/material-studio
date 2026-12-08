// An image input: in0 is the file at its own size, resampled to the graph's. Params: channel
// (RGBA, R, G, B, A), filter (bilinear, nearest). Nearest keeps IDs and wrapped coordinates
// whole: a bilinear blend between 0.98 and 0.02 is a coordinate that exists nowhere.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let d = vec2<f32>(textureDimensions(in0));
    var c: vec4<f32>;
    if (u32(P(1u)) == 1u) {
        c = load0(vec2<i32>(floor(uv * d)));
    } else {
        c = sample0(uv);
    }
    switch u32(P(0u)) {
        case 1u: { return gray(c.r); }
        case 2u: { return gray(c.g); }
        case 3u: { return gray(c.b); }
        case 4u: { return gray(c.a); }
        default: { return c; }
    }
}
