fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    var t = uv.y;
    if (u32(P(0u)) == 0u) { t = uv.x; }
    if (P(1u) > 0.5) { t = 1.0 - abs(2.0 * t - 1.0); }
    return gray(t);
}
