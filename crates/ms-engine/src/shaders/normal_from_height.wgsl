// Godot expects OpenGL-style normal maps (Y+ up). Image rows grow downward, so a height
// that rises toward higher rows tilts the normal toward +Y.
fn h(p: vec2<i32>) -> f32 { return load0(p).r; }
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let a = h(px + vec2<i32>(-1, -1)); let b = h(px + vec2<i32>(0, -1)); let c = h(px + vec2<i32>(1, -1));
    let d = h(px + vec2<i32>(-1, 0));                                    let f = h(px + vec2<i32>(1, 0));
    let g = h(px + vec2<i32>(-1, 1));  let i = h(px + vec2<i32>(0, 1));  let j = h(px + vec2<i32>(1, 1));
    let dx = (c + 2.0 * f + j - a - 2.0 * d - g) / 8.0;
    let dy = (g + 2.0 * i + j - a - 2.0 * b - c) / 8.0;
    // Per-pixel slope shrinks as resolution grows; scale to keep the look constant.
    let k = P(0u) * u.size.x / 256.0;
    // A stretched tile (aspect: X's world length over Y's) has gentler slopes along X.
    let n = normalize(vec3<f32>(-dx * k / max(P(1u), 1e-3), dy * k, 1.0));
    return vec4<f32>(n * 0.5 + 0.5, 1.0);
}
