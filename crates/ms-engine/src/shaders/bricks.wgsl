fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let cols = i32(P(0u));
    // Rows round up to even: alternating row offsets would not tile otherwise.
    let rows = i32(P(1u)) + (i32(P(1u)) & 1);
    let offset = P(2u);
    let gap = P(3u);
    let bevel = P(4u);
    let variation = P(5u);
    let seed = u32(P(6u));
    let row = i32(floor(uv.y * f32(rows)));
    let x = uv.x * f32(cols) + offset * f32(row & 1);
    let col = i32(floor(x));
    let fx = x - f32(col);
    let fy = uv.y * f32(rows) - f32(row);
    let dx = min(fx, 1.0 - fx) / f32(cols);
    let dy = min(fy, 1.0 - fy) / f32(rows);
    // Edge distance in units of the shortest brick side.
    let d = min(dx, dy) * f32(max(cols, rows));
    let g = gap * 0.5;
    var h = clamp((d - g) / max(bevel, 0.0001), 0.0, 1.0);
    h = h * h * (3.0 - 2.0 * h);
    let r = hash22(vec2<i32>(wrapi(vec2<i32>(col, row), vec2<i32>(cols, rows))), seed).x;
    return gray(h * (1.0 - variation * r));
}
