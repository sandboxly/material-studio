// Curvature of a height field: this point against the mean of a ring around it. Convex
// (ridges, edges) reads above 0.5, concave (grooves, cracks) below. Edge wear and dirt masks.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let radius = max(P(0u) * 0.01 * u.size.x, 1.0);
    let strength = P(1u);
    let h0 = load0(px).r;
    var sum = 0.0;
    for (var a = 0; a < 16; a++) {
        let ang = f32(a) * 0.3926991;
        let o = vec2<f32>(cos(ang), sin(ang)) * radius;
        sum += sample0(uv + o / u.size).r;
    }
    let c = h0 - sum / 16.0;
    // The radius is a fraction of the width, so this does not depend on resolution.
    return gray(clamp(0.5 + strength * c * 2.0, 0.0, 1.0));
}
