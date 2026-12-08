fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let c = load0(px);
    let span = max(P(1u) - P(0u), 0.0001);
    let n = clamp((c.rgb - vec3<f32>(P(0u))) / span, vec3<f32>(0.0), vec3<f32>(1.0));
    let g = pow(n, vec3<f32>(1.0 / P(2u)));
    return vec4<f32>(mix(vec3<f32>(P(3u)), vec3<f32>(P(4u)), g), c.a);
}
