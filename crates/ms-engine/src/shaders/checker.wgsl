fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    // `tiles` counts light/dark pairs: an odd number of cells would not tile.
    let c = vec2<i32>(floor(uv * P(0u) * 2.0));
    return gray(f32((c.x + c.y) & 1));
}
