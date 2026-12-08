fn grad(c: vec2<i32>, period: vec2<i32>, seed: u32, f: vec2<f32>) -> f32 {
    let w = wrapi(c, period);
    let a = hash22(w, seed).x * 6.2831853;
    return dot(vec2<f32>(cos(a), sin(a)), f);
}
fn noise(p: vec2<f32>, period: vec2<i32>, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let c = vec2<i32>(i);
    let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = grad(c, period, seed, f);
    let b = grad(c + vec2<i32>(1, 0), period, seed, f - vec2<f32>(1.0, 0.0));
    let d = grad(c + vec2<i32>(0, 1), period, seed, f - vec2<f32>(0.0, 1.0));
    let e = grad(c + vec2<i32>(1, 1), period, seed, f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, t.x), mix(d, e, t.x), t.y);
}
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    var freq = i32(P(0u));
    let octaves = i32(P(1u));
    let persistence = P(2u);
    let seed = u32(P(3u));
    let stretch = i32(P(4u));
    var amp = 1.0;
    var sum = 0.0;
    var norm = 0.0;
    for (var o = 0; o < octaves; o++) {
        // Integer frequencies keep each octave periodic over the unit square.
        let f = vec2<i32>(freq, freq * stretch);
        sum += amp * noise(uv * vec2<f32>(f), f, seed + u32(o) * 101u);
        norm += amp;
        amp *= persistence;
        freq *= 2;
    }
    // A single octave spans about +/-0.707.
    return gray(clamp(0.5 + 0.5 * 1.41421 * sum / norm, 0.0, 1.0));
}
