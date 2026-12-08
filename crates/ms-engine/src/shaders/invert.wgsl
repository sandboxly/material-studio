fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let c = load0(px);
    return vec4<f32>(1.0 - c.rgb, c.a);
}
