// Fraction of nearby samples that rise above this point, across 16 directions and 4 rings.
fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let radius = P(0u) * 0.01 * u.size.x;
    let h0 = load0(px).r;
    var occ = 0.0;
    for (var a = 0; a < 16; a++) {
        let ang = f32(a) * 0.3926991;
        let dir = vec2<f32>(cos(ang), sin(ang));
        for (var r = 1; r <= 4; r++) {
            let o = vec2<i32>(round(dir * radius * f32(r) * 0.25));
            occ += max(load0(px + o).r - h0, 0.0);
        }
    }
    return gray(clamp(1.0 - P(1u) * occ / 64.0 * 2.0, 0.0, 1.0));
}
