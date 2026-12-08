// Scattered lumps: crumbs of soil, pebbles, grit, seeds, twigs and rootlets.
//
// A grid of `scale` cells holds `layers` candidates each. A candidate survives with the
// chance `density` times the density input at its centre (so a noise wired in clumps them),
// and is an ellipse of half-length `size` (cells, between the two size params) and a width
// that length over a random elongation between `aspect_min` and `aspect`, turned at random, its outline made
// lumpy by three angular harmonics. Its height is a dome (`profile` 0 flat-topped, 1 peaked)
// times its own random height. Overlaps keep the highest surface, so a heap reads as lumps
// lying on lumps. Hashes are taken on wrapped cells, so the result tiles.
//
// Output: Height; Random per instance (of the lump on top, 0 where there is none, so a
// gradient map can colour each one); Mask; Edge (1 at a lump's centre, 0 at its outline).

fn sc_hash(c: vec2<i32>, k: u32, seed: u32) -> vec2<f32> {
    return hash22(c, seed * 13u + k * 977u + 3u);
}

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let scale = max(i32(P(0u)), 1);
    let layers = clamp(u32(P(1u)), 1u, 8u);
    let density = P(2u);
    let smin = min(P(3u), P(4u));
    let smax = max(P(3u), P(4u));
    let aspect = max(P(5u), 1.0);
    let spin = P(6u);
    let lump = P(7u);
    let profile = P(8u);
    let hvar = P(9u);
    let mode = u32(P(10u));
    let seed = u32(P(11u));
    let aspect_min = clamp(P(12u), 1.0, aspect);

    let period = vec2<i32>(scale);
    let p = uv * f32(scale);
    let base = vec2<i32>(floor(p));
    let grow = 1.0 + 0.37 * lump;
    let reach = i32(ceil(smax * grow + 0.5));
    let expo = mix(0.12, 2.5, profile);

    var best = -1.0;
    var best_id = 0.0;
    var best_edge = 0.0;
    for (var y = -reach; y <= reach; y++) {
        for (var x = -reach; x <= reach; x++) {
            let c = base + vec2<i32>(x, y);
            let w = wrapi(c, period);
            for (var k = 0u; k < layers; k++) {
                let h0 = sc_hash(w, k * 5u, seed);
                let h1 = sc_hash(w, k * 5u + 1u, seed);
                let h2 = sc_hash(w, k * 5u + 2u, seed);
                let h3 = sc_hash(w, k * 5u + 3u, seed);
                let site = vec2<f32>(c) + h0;
                let keep = density * sample0(fract(site / f32(scale))).r;
                if (h1.x >= keep) { continue; }
                let size = mix(smin, smax, h1.y);
                let elong = mix(aspect_min, aspect, h2.x * h2.x);
                let ang = (h2.y - 0.5) * 6.2831853 * spin;
                let d = p - site;
                let cut = size * grow + 0.02;
                if (dot(d, d) > cut * cut) { continue; }
                let cs = vec2<f32>(cos(ang), sin(ang));
                let l = vec2<f32>(d.x * cs.x + d.y * cs.y, -d.x * cs.y + d.y * cs.x);
                let e = vec2<f32>(l.x / size, l.y * elong / size);
                let th = atan2(e.y, e.x);
                let wob = 1.0 + lump * (0.18 * sin(2.0 * th + h3.x * 6.2831853)
                                      + 0.12 * sin(3.0 * th + h3.y * 6.2831853)
                                      + 0.07 * sin(5.0 * th + h0.x * 6.2831853));
                let r = length(e) / wob;
                if (r >= 1.0) { continue; }
                let top = 1.0 - hvar * sc_hash(w, k * 5u + 4u, seed).x;
                let h = top * pow(max(1.0 - r * r, 0.0), expo);
                if (h > best) {
                    best = h;
                    best_id = 0.02 + 0.98 * sc_hash(w, k * 5u + 4u, seed).y;
                    best_edge = 1.0 - r;
                }
            }
        }
    }
    switch mode {
        case 1u: { return gray(select(0.0, best_id, best >= 0.0)); }
        case 2u: { return gray(select(0.0, 1.0, best >= 0.0)); }
        case 3u: { return gray(max(best_edge, 0.0)); }
        default: { return gray(max(best, 0.0)); }
    }
}
