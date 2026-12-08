// Combine Channels: three gray inputs into R, G and B; alpha 1.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    return vec4<f32>(load0(px).r, load1(px).r, load2(px).r, 1.0);
}
