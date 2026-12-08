// Overlapping courses of slates or shingles, the ridge at the top (V = 0), the eaves below.
//
// Each course lies ON the one below it: a tile's tail (its lower edge) rests on the next
// course, and its head is hidden under the course above. So a pixel shows the first course,
// from its own row down, whose tile covers it: its own course unless it falls in a gap
// between two tiles or in a corner cut away by the tail's shape, in which case the course
// below (offset by half a tile) shows through, and failing that the one below that.
// Height ramps up along each tile towards its tail and drops at the edge, so the result is a
// sawtooth that tiles.

fn sh_grad(c: vec2<i32>, period: vec2<i32>, seed: u32, f: vec2<f32>) -> f32 {
    let a = hash22(wrapi(c, period), seed).x * 6.2831853;
    return dot(vec2<f32>(cos(a), sin(a)), f);
}
fn sh_noise(p: vec2<f32>, period: vec2<i32>, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let c = vec2<i32>(i);
    let t = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let a = sh_grad(c, period, seed, f);
    let b = sh_grad(c + vec2<i32>(1, 0), period, seed, f - vec2<f32>(1.0, 0.0));
    let d = sh_grad(c + vec2<i32>(0, 1), period, seed, f - vec2<f32>(0.0, 1.0));
    let e = sh_grad(c + vec2<i32>(1, 1), period, seed, f - vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, t.x), mix(d, e, t.x), t.y) * 1.41421;
}

// How far (in rows) the tail's edge rises above the row line at `fx` across the tile.
fn sh_lift(shape: u32, fx: f32) -> f32 {
    let c = abs(2.0 * fx - 1.0);
    switch shape {
        case 1u: { return 0.45 * (1.0 - sqrt(max(1.0 - c * c, 0.0))); }
        case 2u: { return 0.55 * c; }
        case 3u: { return 0.38 * max(c - 0.55, 0.0) / 0.45; }
        default: { return 0.0; }
    }
}

struct Hit { inside: bool, edge: f32, t: f32, rnd: f32 };

// Course `r` (any integer; wrapped for hashing) at this pixel.
fn sh_course(r: i32, uv: vec2<f32>, cols: i32, rows: i32) -> Hit {
    let offset = P(2u);
    let shape = u32(P(3u));
    let gap = P(4u);
    let jitter = P(6u);
    let seed = u32(P(8u));
    let wear = P(9u);
    let rw = ((r % rows) + rows) % rows;
    let hr = hash22(vec2<i32>(rw, 3), seed + 17u);
    // Each course is shifted by the offset on alternate rows, plus a random nudge.
    let shift = offset * f32(rw & 1) + jitter * 0.12 * (hr.x - 0.5);
    let x = uv.x * f32(cols) + shift;
    let col = i32(floor(x));
    let cw = ((col % cols) + cols) % cols;
    let fx = x - f32(col);
    let ht = hash22(vec2<i32>(cw, rw), seed);
    let ht2 = hash22(vec2<i32>(cw, rw), seed + 29u);
    // Row coordinate of this pixel, relative to the course's row line (its tails' nominal
    // line is at the bottom of row r, i.e. at y = 1).
    let y = uv.y * f32(rows) - f32(r);
    // The tail: shaped, nudged per tile, tilted a hair, and chipped.
    var tail = 1.0 - sh_lift(shape, fx);
    tail += jitter * (0.08 * (ht.y - 0.5) + 0.05 * (ht2.x - 0.5) * (2.0 * fx - 1.0));
    tail += wear * 0.05 * sh_noise(vec2<f32>(uv.x * f32(cols) * 6.0, f32(rw) * 3.1), vec2<i32>(cols * 6, 1000), seed + 5u);
    // Distances to the edges, in rows (gaps are measured across, in tile widths -> rows).
    let aspect = f32(rows) / f32(cols);
    let g = gap * 0.5;
    let side = (min(fx, 1.0 - fx) - g) * aspect;
    let bottom = tail - y;
    var h: Hit;
    h.inside = side > 0.0 && bottom > 0.0 && y > -1.0;
    h.edge = min(side, bottom);
    h.t = clamp(y / max(tail, 0.2), 0.0, 1.0);
    h.rnd = ht.x;
    return h;
}

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let cols = max(i32(P(0u)), 1);
    // Rows round up to even: alternating offsets would not tile otherwise.
    let rows = i32(P(1u)) + (i32(P(1u)) & 1);
    let thick = P(5u);
    let mode = u32(P(7u));
    let jitter = P(6u);
    let bevel = max(P(10u), 0.001);
    let r0 = i32(floor(uv.y * f32(rows)));

    // A tile reaches its row line and rises above it, so the row above can still own
    // this pixel when its tail dips (jitter); start there.
    var top: Hit;
    var under: Hit;
    var depth = 0;
    var found = false;
    for (var i = -1; i <= 2; i++) {
        let c = sh_course(r0 + i, uv, cols, rows);
        if (!found) {
            if (c.inside) { top = c; depth = i; found = true; }
        } else {
            if (c.inside) { under = c; break; }
        }
    }
    if (!found) {
        // Deep in a gap: the bed below the courses.
        switch mode {
            case 2u: { return gray(0.0); }
            default: { return gray(0.0); }
        }
    }
    let tilt = jitter * 0.15 * (top.rnd - 0.5);
    let h_top = 0.3 + 0.5 * thick * top.t + tilt - 0.04 * f32(depth);
    let h_under = 0.3 + 0.5 * thick * under.t - 0.04 * f32(depth + 1);
    let e = smoothstep(0.0, bevel, top.edge);
    switch mode {
        case 1u: { return gray(top.rnd); }
        case 2u: { return gray(e); }
        case 3u: { return gray(top.t); }
        default: { return gray(clamp(mix(h_under, h_top, e), 0.0, 1.0)); }
    }
}
