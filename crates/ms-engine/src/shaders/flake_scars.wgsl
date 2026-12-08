// Knapped stone. Every cell is one flake scar: a bowl, deepest a little way from its point of
// percussion (the negative bulb), its floor rippled by rings round that point and scored by
// hackles running out from it. The surface is the LOWEST of the bowls, so two scars meet in a
// sharp ridge, an arris, as on a knapped face (the minimum of two bowls is a crest, not a
// valley). Each scar's weight lets it reach past its cell (size variation): a power diagram.
// All in cell units; cells wrap, so it tiles.
//   P0 scale, P1 jitter, P2 size_var, P3 depth, P4 ripples, P5 ripple_count, P6 hackles,
//   P7 ridge_width, P8 mode, P9 seed
const TAU: f32 = 6.2831853;

struct Scar { f: f32, ripple: f32, id: vec2<i32> };

fn scar(p: vec2<f32>, c: vec2<i32>, n: i32, jitter: f32, size_var: f32, rings: f32, hackles: f32, seed: u32) -> Scar {
    let w = wrapi(c, vec2<i32>(n));
    let r0 = hash22(w, seed);
    let r1 = hash22(w, seed + 17u);
    let r2 = hash22(w, seed + 31u);
    let site = vec2<f32>(c) + 0.5 + (r0 - 0.5) * jitter;
    // The blow came from outside the scar, at its platform: the strike point lies off the site,
    // and the bowl is deepest between them (the negative bulb).
    let a = r1.x * TAU;
    let dir = vec2<f32>(cos(a), sin(a));
    let strike = site + dir * (0.55 + 0.3 * r1.y);
    let bowl = site + dir * 0.18;
    let weight = size_var * r2.x * 0.5;
    // Flakes are longer than wide, along the blow: the bowl is stretched along `dir`.
    let q = p - bowl;
    let along = dot(q, dir);
    let across = dot(q, vec2<f32>(-dir.y, dir.x));
    var f = along * along * 0.55 + across * across - weight;
    // Ripples: rings round the strike point, fading out from it; hackles: radial lines near it.
    let ds = distance(p, strike);
    let fade = exp(-ds * 0.9);
    let ring = sin(ds * rings * TAU + r2.y * TAU);
    let ang = atan2(p.y - strike.y, p.x - strike.x);
    let hack = pow(abs(sin(ang * 23.0 + r0.x * 40.0)), 12.0) * smoothstep(0.15, 0.5, ds) * fade;
    var s: Scar;
    s.f = f;
    s.ripple = ring * fade - hack * hackles * 2.0;
    s.id = w;
    return s;
}

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let n = i32(P(0u));
    let jitter = P(1u);
    let size_var = P(2u);
    let depth = P(3u);
    let ripples = P(4u);
    let rings = P(5u);
    let hackles = P(6u);
    let ridge_w = P(7u);
    let mode = u32(P(8u));
    let seed = u32(P(9u));
    let p = uv * f32(n);
    let base = vec2<i32>(floor(p));
    var best: Scar;
    best.f = 1e9;
    var second = 1e9;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let s = scar(p, base + vec2<i32>(x, y), n, jitter, size_var, rings, hackles, seed);
            if (s.f < best.f) { second = best.f; best = s; } else if (s.f < second) { second = s.f; }
        }
    }
    let ridge = 1.0 - smoothstep(0.0, ridge_w, second - best.f);
    switch mode {
        case 1u: { return gray(hash22(best.id, seed + 5u).x); }
        case 2u: { return gray(ridge); }
        case 3u: { return gray(clamp(0.5 + 0.5 * best.ripple, 0.0, 1.0)); }
        default: {
            // The bowl's floor near 0.1, a ridge near 0.9 at depth 0.5; ripples ride on it.
            let h = 0.1 + best.f * (0.4 + 2.4 * depth) + best.ripple * ripples * 0.04;
            return gray(clamp(h, 0.0, 1.0));
        }
    }
}
