// Crack networks: the crazing of fired or dried clay and mud, the checking of charcoal, the
// joints of dry-laid stone. Cracks are measured as a true distance to a cell border, so their
// width is even in every direction and a gradient map can round off the blocks between them.
//
// Space: x has `scale` cells across, y `scale * stretch`, so with stretch > 1 the blocks are
// long along X (U, the grain, as in Wood Grain). Distances are taken in an ISOTROPIC frame in
// which an x cell is 1 unit wide; `width` and `rounding` are in those units.
//
// Crazed: a jittered Voronoi whose borders are the cracks; with `breakup` > 0 that share of
//   the cells is split again by finer, shallower cracks (a craze within a craze).
// Blocky: charcoal's checking. Long cracks along X wander between rows; cross cracks, a little
//   slanted, cut each row into blocks; `breakup` is the share of cross cracks that exist.
//
// Output: Height (1 on the surface, crack bottoms near 0, block edges rounded over `rounding`);
// Crack mask; Cell ID (a random value per block, to colour each one); Distance to the nearest
// crack (0 in it, 1 at half a cell). Hashes are taken on wrapped cells, so the result tiles.

fn ck_hash(c: vec2<i32>, period: vec2<i32>, k: u32, seed: u32) -> vec2<f32> {
    return hash22(wrapi(c, period), seed * 31u + k * 977u + 5u);
}

fn ck_vnoise(p: vec2<f32>, period: vec2<i32>, seed: u32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let c = vec2<i32>(i);
    let t = f * f * (3.0 - 2.0 * f);
    let a = ck_hash(c, period, 0u, seed).x;
    let b = ck_hash(c + vec2<i32>(1, 0), period, 0u, seed).x;
    let d = ck_hash(c + vec2<i32>(0, 1), period, 0u, seed).x;
    let e = ck_hash(c + vec2<i32>(1, 1), period, 0u, seed).x;
    return mix(mix(a, b, t.x), mix(d, e, t.x), t.y);
}

// Two octaves of value noise over the grid, period-safe (frequencies are integer multiples).
fn ck_fbm(g: vec2<f32>, gp: vec2<i32>, mul: i32, seed: u32) -> f32 {
    let p1 = gp * mul;
    let n1 = ck_vnoise(g * f32(mul), p1, seed);
    let n2 = ck_vnoise(g * f32(mul * 2), p1 * 2, seed + 7u);
    return n1 * 0.67 + n2 * 0.33;
}

struct Cell { dist: f32, id: f32 };

// Distance from `m` to the border of its Voronoi cell, sites one per grid cell, grid `gp`
// cells over the tile, cell size (1, 1/stretch) in the isotropic frame.
fn ck_voronoi(m: vec2<f32>, gp: vec2<i32>, stretch: f32, jitter: f32, seed: u32, k: u32) -> Cell {
    let cs = vec2<f32>(1.0, 1.0 / stretch);
    let g = m / cs;
    let base = vec2<i32>(floor(g));
    let ry = i32(ceil(2.0 * stretch)) + 1;
    var best = 1e9;
    var s1 = vec2<f32>(0.0);
    var id = vec2<i32>(0);
    for (var y = -ry; y <= ry; y++) {
        for (var x = -2; x <= 2; x++) {
            let c = base + vec2<i32>(x, y);
            let s = (vec2<f32>(c) + 0.5 + (ck_hash(c, gp, k, seed) - 0.5) * jitter) * cs;
            let d = dot(m - s, m - s);
            if (d < best) { best = d; s1 = s; id = c; }
        }
    }
    var edge = 1e9;
    let b1 = vec2<i32>(floor(s1 / cs));
    for (var y = -ry - 1; y <= ry + 1; y++) {
        for (var x = -3; x <= 3; x++) {
            let c = b1 + vec2<i32>(x, y);
            if (c.x == id.x && c.y == id.y) { continue; }
            let s = (vec2<f32>(c) + 0.5 + (ck_hash(c, gp, k, seed) - 0.5) * jitter) * cs;
            let n = s - s1;
            let l = length(n);
            if (l < 1e-5) { continue; }
            edge = min(edge, dot(m - 0.5 * (s1 + s), n / l) * -1.0);
        }
    }
    return Cell(max(edge, 0.0), ck_hash(id, gp, k + 50u, seed).x);
}

// Charcoal checking. Rows of the grid are bounded by wandering long cracks; inside a row,
// slanted cross cracks at jittered positions, present with the chance `breakup`.
fn ck_blocky(m: vec2<f32>, gp: vec2<i32>, stretch: f32, jitter: f32, breakup: f32,
             slant: f32, seed: u32) -> Cell {
    let gy = m.y * stretch;
    let j0 = i32(floor(gy));
    // The boundary below row j at x: j + a wander of up to 0.4 rows.
    var bj: array<f32, 4>;
    for (var t = 0; t < 4; t++) {
        let j = j0 - 1 + t;
        let w = ck_vnoise(vec2<f32>(m.x * 2.0, f32(j)), vec2<i32>(gp.x * 2, gp.y), seed + 11u);
        bj[t] = f32(j) + (w - 0.5) * 0.8 * jitter;
    }
    var r = 1;
    if (gy < bj[1]) { r = 0; } else if (gy >= bj[2]) { r = 2; }
    let row = j0 - 1 + r;
    let lo = bj[r];
    let hi = bj[r + 1];
    var edge = min(gy - lo, hi - gy) / stretch;
    let yc = (gy - 0.5 * (lo + hi)) / stretch;
    // Cross cracks: one candidate per x cell, k from floor(x)-3 to +3.
    let bx = i32(floor(m.x));
    var left = -1e9;
    var left_k = bx - 4;
    for (var x = -3; x <= 3; x++) {
        let k = bx + x;
        let h = ck_hash(vec2<i32>(k, row), gp, 3u, seed);
        if (h.y >= breakup) { continue; }
        let tilt = (ck_hash(vec2<i32>(k, row), gp, 4u, seed).x - 0.5) * 2.0 * slant;
        let at = f32(k) + 0.5 + (h.x - 0.5) * jitter + tilt * yc;
        let d = (m.x - at) / sqrt(1.0 + tilt * tilt);
        edge = min(edge, abs(d));
        if (m.x >= at && at > left) { left = at; left_k = k; }
    }
    return Cell(max(edge, 0.0), ck_hash(vec2<i32>(left_k, row), gp, 5u, seed).x);
}

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let scale = max(i32(P(0u)), 1);
    let stretch_i = clamp(i32(P(1u)), 1, 8);
    let style = u32(P(2u));
    let jitter = P(3u);
    let width = P(4u);
    let wvar = P(5u);
    let ragged = P(6u);
    let breakup = P(7u);
    let rounding = P(8u);
    let mode = u32(P(9u));
    let seed = u32(P(10u));
    let slant = P(11u);

    let stretch = f32(stretch_i);
    let gp = vec2<i32>(scale, scale * stretch_i);
    let g = uv * vec2<f32>(gp);
    // Ragged walls: the lookup point wanders by a two-octave noise, a share of a short cell.
    let amp = ragged * 0.22 / sqrt(stretch);
    let wx = ck_fbm(g, gp, 3, seed + 101u) - 0.5;
    let wy = ck_fbm(g, gp, 3, seed + 202u) - 0.5;
    let m = vec2<f32>(g.x, g.y / stretch) + vec2<f32>(wx, wy) * amp * 2.0;

    var c: Cell;
    var d2 = 1e9;
    if (style == 1u) {
        c = ck_blocky(m, gp, stretch, jitter, breakup, slant, seed);
    } else {
        c = ck_voronoi(m, gp, stretch, jitter, seed, 0u);
        if (breakup > 0.0 && c.id < breakup) {
            let s = ck_voronoi(m * 2.0, gp * 2, stretch, jitter, seed, 1u);
            d2 = s.dist * 0.5;
        }
    }
    // Width wanders along the crack.
    let wn = ck_fbm(g, gp, 2, seed + 303u);
    let hw = max(0.5 * width * mix(1.0, 0.3 + 1.4 * wn, wvar), 1e-4);
    let hw2 = hw * 0.55;

    switch mode {
        case 1u: {
            let a = 1.0 - smoothstep(hw * 0.75, hw * 1.25, c.dist);
            let b = 1.0 - smoothstep(hw2 * 0.75, hw2 * 1.25, d2);
            return gray(max(a, b * 0.7));
        }
        case 2u: { return gray(c.id); }
        case 3u: { return gray(clamp(min(c.dist, d2) / 0.5, 0.0, 1.0)); }
        default: {
            // Crack: a narrow V to 0.1 at the bottom; then a rounded shoulder up to 1.
            var h = 1.0;
            if (c.dist < hw) {
                h = 0.1 + 0.3 * c.dist / hw;
            } else {
                let t = clamp((c.dist - hw) / max(rounding, 1e-4), 0.0, 1.0);
                h = 0.4 + 0.6 * sqrt(t * (2.0 - t));
            }
            if (d2 < hw2) {
                h = min(h, 0.55 + 0.25 * d2 / hw2);
            } else if (d2 < 1e8) {
                let t = clamp((d2 - hw2) / max(rounding * 0.5, 1e-4), 0.0, 1.0);
                h = min(h, 0.8 + 0.2 * sqrt(t * (2.0 - t)));
            }
            return gray(h);
        }
    }
}
