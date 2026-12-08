// Wood seen on a board's face: U runs along the grain, V across it.
//
// A ring is a level set of a PHASE that grows with V (`rings` per texture) and is bent by
// low-frequency noise, so where the bend outruns the growth the level sets close into the
// cathedral arches of flat-sawn boards. Each ring is earlywood then latewood, the latewood
// ending abruptly where the next year's earlywood starts. Weathering erodes the soft
// earlywood, so in "Relief" the latewood stands proud: the silver-grey barn board look.
// Knots are bumps in the phase, which makes the rings flow round them as eyes, with a hard
// core of their own; drying checks are cracks that follow one ring for a stretch.
// Everything is periodic over the unit square, so the output tiles.

fn wg_grad(c: vec2<i32>, period: vec2<i32>, seed: u32, f: vec2<f32>) -> f32 {
    let a = hash22(wrapi(c, period), seed).x * 6.2831853;
    return dot(vec2<f32>(cos(a), sin(a)), f);
}
fn wg_noise(p: vec2<f32>, period: vec2<i32>, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let c = vec2<i32>(i);
    let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = wg_grad(c, period, seed, f);
    let b = wg_grad(c + vec2<i32>(1, 0), period, seed, f - vec2<f32>(1.0, 0.0));
    let d = wg_grad(c + vec2<i32>(0, 1), period, seed, f - vec2<f32>(0.0, 1.0));
    let e = wg_grad(c + vec2<i32>(1, 1), period, seed, f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, t.x), mix(d, e, t.x), t.y) * 1.41421;
}
// Periodic fbm, roughly -1..1. `f` is the base frequency per axis (integers keep it tiling).
fn wg_fbm(uv: vec2<f32>, f: vec2<i32>, octaves: i32, seed: u32) -> f32 {
    var fr = f;
    var amp = 1.0;
    var sum = 0.0;
    var norm = 0.0;
    for (var o = 0; o < octaves; o++) {
        sum += amp * wg_noise(uv * vec2<f32>(fr), fr, seed + u32(o) * 131u);
        norm += amp;
        amp *= 0.5;
        fr *= 2;
    }
    return sum / norm;
}
// Shortest offset on the torus.
fn wg_wrap(d: vec2<f32>) -> vec2<f32> { return d - round(d); }

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let rings = f32(max(i32(P(0u)), 1));
    let figure = P(1u);
    let wavy = P(2u);
    let late = P(3u);
    let knots = i32(P(4u));
    let ksize = P(5u);
    let fibre = P(6u);
    let mode = u32(P(7u));
    let seed = u32(P(8u));
    let checks = P(9u);
    // The tile's world aspect (U length / V length): knots and checks are sized in the world.
    let aspect = max(P(10u), 0.25);

    // Ring phase: growth across, a broad bend for the figure, a fine wobble.
    var ph = rings * uv.y;
    ph += figure * rings * 0.22 * wg_fbm(uv, vec2<i32>(2, 3), 2, seed + 11u);
    ph += wavy * 1.5 * wg_fbm(uv, vec2<i32>(3, 12), 3, seed + 23u);
    // Growth years differ: ring spacing swells and tightens across the board. A term in V
    // alone (one period along U) bends every ring the same way, so it only respaces them.
    ph += rings * 0.035 * wg_fbm(uv, vec2<i32>(1, 5), 3, seed + 31u);

    // Knots: an oval bump in the phase (rings bulge round it) and a core.
    var core = 0.0;
    var core_ring = 0.0;
    for (var k = 0; k < knots; k++) {
        let h = hash22(vec2<i32>(k, 7), seed + 3u);
        let h2 = hash22(vec2<i32>(k, 9), seed + 5u);
        let r = ksize * (0.6 + 0.8 * h2.x);
        // Knots are stretched along the grain where a branch was cut at a slant.
        var d = wg_wrap(uv - h);
        d.x = d.x * aspect / (1.3 + 1.2 * h2.y);
        let dist = length(d);
        // The rings close round the knot as an eye; the bump is wide and centred on it.
        ph += 2.0 * rings * r * exp(-(dist * dist) / (6.0 * r * r));
        let c = 1.0 - smoothstep(r * 0.85, r * 1.05, dist);
        if (c > core) {
            core = c;
            core_ring = fract(dist / r * 3.0);
        }
    }

    // Earlywood -> latewood within one ring; the latewood ends sharply at the ring boundary.
    let t = fract(ph);
    let lw = smoothstep(1.0 - late - 0.12, 1.0 - late + 0.04, t) * (1.0 - smoothstep(0.965, 1.0, t));

    // Drying checks: hashed per (ring, stretch along the grain), each a hairline at a fixed
    // phase inside its ring, tapering at both ends.
    var crack = 0.0;
    if (checks > 0.0) {
        let segs = max(i32(round(6.0 * aspect)), 1);
        let j = i32(floor(ph));
        let jw = ((j % i32(rings)) + i32(rings)) % i32(rings);
        let s = i32(floor(uv.x * f32(segs)));
        let hs = hash22(vec2<i32>(jw, ((s % segs) + segs) % segs), seed + 41u);
        if (hs.x < checks * 0.35) {
            let hl = hash22(vec2<i32>(jw, s + 97), seed + 43u);
            let x0 = (f32(s) + 0.1 + 0.3 * hl.x) / f32(segs);
            let len = (0.3 + 0.6 * hl.y) / f32(segs);
            let a = (uv.x - x0) / len;
            if (a > 0.0 && a < 1.0) {
                let taper = pow(sin(3.14159 * a), 0.6);
                let pc = 0.25 + 0.5 * hs.y;
                // Width in texels, independent of resolution.
                let w = (0.4 + 1.6 * taper) / u.size.y * rings;
                crack = taper * (1.0 - smoothstep(w * 0.5, w, abs(t - pc)));
            }
        }
    }

    // Fibre: very fine streaks along the grain.
    let fib = wg_fbm(uv, vec2<i32>(6, 192), 3, seed + 61u);

    switch mode {
        case 1u: { return gray(clamp(max(lw, core * (0.6 + 0.4 * core_ring)), 0.0, 1.0)); }
        case 2u: { return gray(core); }
        case 3u: { return gray(crack); }
        case 4u: { return gray(t); }
        default: {
            var h = 0.42 + 0.3 * lw + fibre * 0.12 * fib;
            h = mix(h, 0.72 - 0.15 * core_ring, core);
            h -= 0.4 * crack;
            return gray(clamp(h, 0.0, 1.0));
        }
    }
}
