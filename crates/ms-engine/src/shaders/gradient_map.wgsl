fn stop_pos(i: u32) -> f32 { return P(4u + i * 4u); }
fn stop_col(i: u32) -> vec3<f32> { return vec3<f32>(P(5u + i * 4u), P(6u + i * 4u), P(7u + i * 4u)); }
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let x = load0(px).r;
    let n = u32(P(0u));
    if (x <= stop_pos(0u)) { return vec4<f32>(stop_col(0u), 1.0); }
    for (var i = 1u; i < n; i++) {
        if (x <= stop_pos(i)) {
            let a = stop_pos(i - 1u);
            let t = (x - a) / max(stop_pos(i) - a, 0.0001);
            return vec4<f32>(mix(stop_col(i - 1u), stop_col(i), t), 1.0);
        }
    }
    return vec4<f32>(stop_col(n - 1u), 1.0);
}
