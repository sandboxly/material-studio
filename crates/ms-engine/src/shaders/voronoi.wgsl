fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let scale = i32(P(0u));
    let jitter = P(1u);
    let mode = u32(P(2u));
    let seed = u32(P(3u));
    let p = uv * f32(scale);
    let base = vec2<i32>(floor(p));
    var f1 = 1e9;
    var f2 = 1e9;
    var id = vec2<i32>(0);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let c = base + vec2<i32>(x, y);
            let w = wrapi(c, vec2<i32>(scale));
            let site = vec2<f32>(c) + 0.5 + (hash22(w, seed) - 0.5) * jitter;
            let d = distance(p, site);
            if (d < f1) { f2 = f1; f1 = d; id = w; } else if (d < f2) { f2 = d; }
        }
    }
    switch mode {
        case 1u: { return gray(clamp(f2 - f1, 0.0, 1.0)); }
        case 2u: { return gray(hash22(id, seed + 1u).x); }
        default: { return gray(clamp(f1, 0.0, 1.0)); }
    }
}
