fn rgb2hsl(c: vec3<f32>) -> vec3<f32> {
    let mx = max(c.r, max(c.g, c.b));
    let mn = min(c.r, min(c.g, c.b));
    let l = (mx + mn) * 0.5;
    let d = mx - mn;
    if (d < 0.00001) { return vec3<f32>(0.0, 0.0, l); }
    let s = d / max(1.0 - abs(2.0 * l - 1.0), 0.00001);
    var h = 0.0;
    if (mx == c.r) { h = (c.g - c.b) / d; if (h < 0.0) { h += 6.0; } }
    else if (mx == c.g) { h = (c.b - c.r) / d + 2.0; }
    else { h = (c.r - c.g) / d + 4.0; }
    return vec3<f32>(h / 6.0, s, l);
}
fn hsl2rgb(c: vec3<f32>) -> vec3<f32> {
    let k = fract(vec3<f32>(c.x) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0;
    let rgb = clamp(abs(k - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0));
    return c.z + c.y * (rgb - 0.5) * (1.0 - abs(2.0 * c.z - 1.0));
}
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let c = load0(px);
    var h = rgb2hsl(c.rgb);
    h.x = fract(h.x + P(0u) + 1.0);
    h.y = clamp(h.y * P(1u), 0.0, 1.0);
    h.z = clamp(h.z * P(2u), 0.0, 1.0);
    return vec4<f32>(hsl2rgb(h), c.a);
}
