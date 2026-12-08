fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    var q = uv - 0.5;
    switch u32(P(2u)) {
        case 1u: { q = vec2<f32>(-q.y, q.x); }
        case 2u: { q = -q; }
        case 3u: { q = vec2<f32>(q.y, -q.x); }
        default: {}
    }
    q = q + 0.5;
    return sample0(q * vec2<f32>(P(0u), P(1u)) + vec2<f32>(P(3u), P(4u)));
}
