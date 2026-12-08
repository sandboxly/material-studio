// Box filter for thumbnails, capped at 8x8 samples per texel so huge sources stay cheap.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let src = vec2<f32>(textureDimensions(in0));
    let n = 8;
    var sum = vec4<f32>(0.0);
    for (var y = 0; y < n; y++) {
        for (var x = 0; x < n; x++) {
            let o = (vec2<f32>(f32(x), f32(y)) + 0.5) / f32(n);
            let q = (vec2<f32>(px) + o) / u.size;
            sum += load0(vec2<i32>(q * src));
        }
    }
    return sum / f32(n * n);
}
