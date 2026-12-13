// Reoriented normal mapping (Barre-Brisebois and Hill 2012), OpenGL tangent space (Y+ up) on
// both inputs, as normal_from_height writes. A base that unpacks with z <= 0 is a texel the bake
// never reached: the detail alone. A detail with z <= 0 is flat.
fn unpack(c: vec4<f32>) -> vec3<f32> { return c.rgb * 2.0 - 1.0; }
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    var b = unpack(load0(px));
    var d = unpack(load1(px));
    let k = P(0u) * load2(px).r;
    if (d.z <= 0.0) { d = vec3<f32>(0.0, 0.0, 1.0); }
    d = normalize(vec3<f32>(d.xy * k, d.z));
    if (b.z <= 0.0) { return vec4<f32>(d * 0.5 + 0.5, 1.0); }
    b = normalize(b);
    let t = b + vec3<f32>(0.0, 0.0, 1.0);
    let u = vec3<f32>(-d.xy, d.z);
    let r = normalize(t * dot(t, u) / t.z - u);
    return vec4<f32>(r * 0.5 + 0.5, 1.0);
}
