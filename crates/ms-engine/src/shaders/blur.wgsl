// Separable Gaussian: pass 0 horizontal, pass 1 vertical. Radius is relative to the width,
// and the sample stride grows with it, so the result does not depend on resolution.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let radius = P(0u) * 0.01 * u.size.x;
    if (radius < 0.25) { return load0(px); }
    var dir = vec2<i32>(1, 0);
    if (u.pass_index > 0.5) { dir = vec2<i32>(0, 1); }
    let stride = max(i32(ceil(radius / 64.0)), 1);
    let steps = i32(ceil(radius)) / stride + 1;
    let sigma = max(radius * 0.5, 0.5);
    var sum = vec4<f32>(0.0);
    var norm = 0.0;
    for (var i = -steps; i <= steps; i++) {
        let d = f32(i * stride);
        let w = exp(-(d * d) / (2.0 * sigma * sigma));
        sum += load0(px + dir * (i * stride)) * w;
        norm += w;
    }
    return sum / norm;
}
