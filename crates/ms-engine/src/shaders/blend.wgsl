fn overlay(b: f32, f: f32) -> f32 {
    if (b < 0.5) { return 2.0 * b * f; }
    return 1.0 - 2.0 * (1.0 - b) * (1.0 - f);
}
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let f = load0(px);
    let b = load1(px);
    let mask = load2(px).r;
    var r = f.rgb;
    switch u32(P(0u)) {
        case 1u: { r = b.rgb + f.rgb; }
        case 2u: { r = b.rgb - f.rgb; }
        case 3u: { r = b.rgb * f.rgb; }
        case 4u: { r = 1.0 - (1.0 - b.rgb) * (1.0 - f.rgb); }
        case 5u: { r = vec3<f32>(overlay(b.r, f.r), overlay(b.g, f.g), overlay(b.b, f.b)); }
        case 6u: { r = min(b.rgb, f.rgb); }
        case 7u: { r = max(b.rgb, f.rgb); }
        default: {}
    }
    r = clamp(r, vec3<f32>(0.0), vec3<f32>(1.0));
    let k = P(1u) * mask;
    return vec4<f32>(mix(b.rgb, r, k), mix(b.a, f.a, k));
}
