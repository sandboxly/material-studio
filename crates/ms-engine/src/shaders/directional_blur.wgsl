// Box-weighted smear along one direction, centred: fibres, streaks, rain runs.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let ang = P(0u) * 0.01745329;
    let len = P(1u) * 0.01;
    if (len <= 0.0) { return load0(px); }
    let dir = vec2<f32>(cos(ang), sin(ang)) * len;
    let n = 48;
    var sum = vec4<f32>(0.0);
    for (var i = 0; i < n; i++) {
        let s = (f32(i) + 0.5) / f32(n) - 0.5;
        sum += sample0(uv + dir * s);
    }
    return sum / f32(n);
}
