fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let kind = u32(P(0u));
    let r = P(1u) * 0.5;
    let soft = max(P(2u) * 0.5, 0.0001);
    let q = uv - 0.5;
    if (kind == 2u) {
        let n = length(q) / max(r, 0.0001);
        return gray(sqrt(max(1.0 - n * n, 0.0)));
    }
    var d = length(q);
    if (kind == 1u) { d = max(abs(q.x), abs(q.y)); }
    let t = clamp((r - d) / soft, 0.0, 1.0);
    return gray(t * t * (3.0 - 2.0 * t));
}
