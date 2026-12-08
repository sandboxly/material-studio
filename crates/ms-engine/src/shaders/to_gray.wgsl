fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    return gray(dot(load0(px).rgb, vec3<f32>(0.2126, 0.7152, 0.0722)));
}
