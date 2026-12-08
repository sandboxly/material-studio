// Stones (Scattered; see Packed below for a laid wall): separate, CONVEX, rounded stones scattered one per grid cell, with gaps between them:
// the glacial boulders of a fieldstone wall, cobbles, pebbles; at a low density, the odd dent or
// chip in a surface (inverted). Written against reference photos of fieldstone walls
// (Langsommar's smelter, 2026-11-13): such stones are ovals and soft polygons with SMOOTH
// outlines and domed faces, of very different sizes, the gaps packed with small chinking
// stones. A Voronoi partition (Cracks) cannot make that: its cells meet edge to edge and come
// out polygonal, or wavy once warped.
//
// Space: x has `scale` cells across, y `scale * stretch`, so with stretch > 1 the stones lie
// long along X. Distances are taken in an isotropic frame in which an x cell is 1 unit wide.
//
// A stone: a superellipse (`squareness` from an ellipse to a rounded box), its radius varied by
// the low harmonics 2, 3 and 5 (`lumpiness`; low harmonics keep it a blob, never a star),
// widened by `elongation` (laid on its flat side), turned by up to `tilt`, sized `size` of its cell +- `size_var`. Its face is a dome
// sqrt(1 - d^k): k = 2 a hemisphere, k large a flat face with a rounded arris (`dome`), each
// stone standing out by its own amount. Where stones overlap the higher one wins, as the
// nearer stone does in a wall, and a joint is cut where they meet. `chinks` adds a second layer at twice the frequency, smaller
// and lower, that fills the gaps.
//
// Output: Height (0 in the gaps); Stone mask; Stone ID (a random value per stone, 0 in the
// gaps); Distance (0 at a stone's outline, 1 at its centre). Hashes are taken on wrapped
// cells, so the result tiles.

fn st_hash(c: vec2<i32>, period: vec2<i32>, k: u32, seed: u32) -> vec2<f32> {
    return hash22(wrapi(c, period), seed * 37u + k * 1013u + 11u);
}

// A point belongs to the stone it lies deepest inside (the smallest normalised distance d,
// 0 at the centre, 1 at the outline); d2 is the runner-up's, so a joint is cut where two
// overlapping stones are equally near. Owning by HEIGHT instead (the higher stone wins) left a
// soft crease, or, cut where heights were equal, wide dark smears across flat-topped
// neighbours (measured, 2026-11-13).
struct Hit { h: f32, d: f32, id: f32, d2: f32 };

fn st_layer(m: vec2<f32>, gp: vec2<i32>, stretch: f32, size: f32, size_var: f32, square: f32,
            lump: f32, tilt: f32, dome: f32, density: f32, jitter: f32, elong: f32, seed: u32,
            layer: u32, hmul: f32) -> Hit {
    let cs = vec2<f32>(1.0, 1.0 / stretch);
    let g = m / cs;
    let base = vec2<i32>(floor(g));
    let ry = i32(ceil(stretch)) + 1;
    var best = Hit(0.0, 1.0, 0.0, 1.0);
    for (var y = -ry; y <= ry; y++) {
        for (var x = -2; x <= 2; x++) {
            let c = base + vec2<i32>(x, y);
            let h0 = st_hash(c, gp, layer * 8u + 0u, seed);
            if (h0.y > density) { continue; }
            let h1 = st_hash(c, gp, layer * 8u + 1u, seed);
            let h2 = st_hash(c, gp, layer * 8u + 2u, seed);
            let h3 = st_hash(c, gp, layer * 8u + 3u, seed);
            let h4 = st_hash(c, gp, layer * 8u + 4u, seed);
            let s = (vec2<f32>(c) + 0.5 + (vec2<f32>(h0.x, h1.x) - 0.5) * jitter) * cs;
            let r = 0.5 * size * (1.0 + (h1.y - 0.5) * 2.0 * size_var);
            // `elongation`: stones are laid on their flat side, wider than tall
            let aspect = sqrt(1.0 + elong * 0.9) * (1.0 + (h2.x - 0.5) * 0.45);
            let rad = vec2<f32>(r * aspect, r / aspect / stretch);
            let a = (h2.y - 0.5) * 2.0 * tilt;
            let ca = cos(a);
            let sa = sin(a);
            let v = m - s;
            let q = vec2<f32>(ca * v.x + sa * v.y, -sa * v.x + ca * v.y) / max(rad, vec2<f32>(1e-4));
            let n = mix(2.0, 5.0, square);
            let aq = abs(q) + 1e-6;
            let d0 = pow(pow(aq.x, n) + pow(aq.y, n), 1.0 / n);
            let th = atan2(q.y, q.x);
            let ro = 1.0 + lump * (0.13 * cos(2.0 * th + h3.x * 6.2832)
                                 + 0.08 * cos(3.0 * th + h3.y * 6.2832)
                                 + 0.035 * cos(5.0 * th + h4.x * 6.2832));
            let d = d0 / ro;
            if (d >= 1.0) { continue; }
            // per stone: a rounder or a flatter face around `dome`
            let k = mix(2.0, 12.0, clamp(1.0 - dome + (h4.y - 0.5) * 0.7, 0.0, 1.0));
            let proud = mix(0.62, 1.0, h0.x * 0.5 + h4.y * 0.5) * hmul;
            let h = proud * sqrt(max(1.0 - pow(d, k), 0.0));
            if (d < best.d) {
                best = Hit(h, d, st_hash(c, gp, layer * 8u + 5u, seed).x * 0.999 + 0.001, best.d);
            } else if (d < best.d2) {
                best.d2 = d;
            }
        }
    }
    return best;
}

// ---- Packed: a laid wall ------------------------------------------------------------------
// Each stone FILLS the room its neighbours leave it, less a mortar joint: a POWER diagram (a
// Voronoi whose sites carry weights, so a heavier stone takes more room and a light one is a
// chink), each cell's stone a rounded polygon (st_packed), so it is convex. Joints are even (each stone sits back by its own amount),
// so no gap grows bigger than a joint and no two stones fuse -- both faults of Scattered on a
// wall, where stones are dropped and sized blind to their neighbours (2026-11-13: "mortar-filled
// gaps that are just way too big ... stones are fused into one").

struct Packed { q: f32, id: f32, r: f32, k: f32 };

fn st_site(c: vec2<i32>, gp: vec2<i32>, cs: vec2<f32>, jitter: f32, seed: u32) -> vec2<f32> {
    return (vec2<f32>(c) + 0.5 + (st_hash(c, gp, 30u, seed) - 0.5) * jitter) * cs;
}

fn st_weight(c: vec2<i32>, gp: vec2<i32>, wvar: f32, seed: u32) -> f32 {
    // in squared cell units; a power cell grows (or shrinks to a chink) with its weight
    return (st_hash(c, gp, 31u, seed).x - 0.5) * wvar * 0.32;
}

// The stone of a power cell is a ROUNDED POLYGON: the cell shrunk by `inset` (half a joint
// plus the corner radius), grown back by the radius. q is the distance from m to the shrunk
// polygon, sqrt(sum of max(0, inset - e_i)^2) over the cell's half-planes (e_i the signed
// distance to each power bisector): exact along a side and round at a corner, and convex as a
// function of m, so {q < radius} is a CONVEX stone with no cavities and straight sides kept
// where the joints are (asked: "convex shape without cavities", "rounded ... the distinctive
// field stone look"). A soft-min of the bisector distances, tried first, rounded the corners
// but shrank every stone by k*ln(neighbours): pebbles in a sea of mortar.
fn st_packed(m: vec2<f32>, gp: vec2<i32>, cs: vec2<f32>, wvar: f32, jitter: f32, inset: f32,
             rad: f32, seed: u32) -> Packed {
    let g = m / cs;
    let base = vec2<i32>(floor(g));
    var best = 1e9;
    var s1 = vec2<f32>(0.0);
    var w1 = 0.0;
    var id = vec2<i32>(0);
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let c = base + vec2<i32>(x, y);
            let s = st_site(c, gp, cs, jitter, seed);
            let w = st_weight(c, gp, wvar, seed);
            let pd = dot(m - s, m - s) - w;
            if (pd < best) { best = pd; s1 = s; w1 = w; id = c; }
        }
    }
    let hs = st_hash(id, gp, 32u, seed);
    // each stone sits back by its own amount: the joint varies a little, stone to stone
    // (only the JOINT part varies: scaling the whole inset, radius and all, let some stones
    // reach the bisector and touch their neighbour along a hairline -- measured)
    let ins = rad + (inset - rad) * mix(0.6, 1.5, hs.y);
    var acc = 0.0;
    for (var y = -3; y <= 3; y++) {
        for (var x = -3; x <= 3; x++) {
            if (x == 0 && y == 0) { continue; }
            let c = id + vec2<i32>(x, y);
            let s = st_site(c, gp, cs, jitter, seed);
            let w = st_weight(c, gp, wvar, seed);
            let l = length(s - s1);
            if (l < 1e-5) { continue; }
            let e = (dot(m - s, m - s) - w - dot(m - s1, m - s1) + w1) / (2.0 * l);
            let o = max(ins - e, 0.0);
            acc += o * o;
        }
    }
    return Packed(sqrt(acc), hs.x * 0.999 + 0.001, length(m - s1), hs.y);
}

fn shade_packed(uv: vec2<f32>, scale: i32, elong: f32, size_var: f32, square: f32,
                dome: f32, jitter: f32, joint: f32, mode: u32, seed: u32) -> vec4<f32> {
    // rows: elongation makes the cells (so the stones) wider than tall, laid on the flat side
    let gy = max(i32(round(f32(scale) * (1.0 + elong * 0.9))), 1);
    let gp = vec2<i32>(scale, gy);
    let cs = vec2<f32>(1.0, f32(scale) / f32(gy));
    let g = uv * vec2<f32>(gp);
    // NO warp of the lookup point: it would push dents into the outlines. Shape variety comes
    // from the sites' jitter, size variety from the weights.
    let m = g * cs;
    // the corner radius, in cells: large is a pillowy fieldstone, small a squared block
    let rad = mix(0.3, 0.04, square) * cs.y;
    let p = st_packed(m, gp, cs, size_var, jitter, 0.5 * joint + rad, rad, seed);
    let inside = p.q < rad;
    // the face: rounded over at the rim (a quarter circle across the radius), a crown on top
    let t = clamp((rad - p.q) / rad, 0.0, 1.0);
    let crown = 1.0 - 0.3 * dome * min(p.r * p.r / (0.3 * cs.y), 1.0);
    let proud = mix(0.72, 1.0, fract(p.id * 7.31));
    let sh = pow(t * (2.0 - t), mix(0.5, 0.8, dome));
    var h = 0.0;
    if (inside) { h = proud * crown * sh; }
    switch mode {
        case 1u: { return gray(select(0.0, 1.0, inside)); }
        case 2u: { return gray(select(0.0, p.id, inside)); }
        case 3u: { return gray(select(0.0, t, inside)); }
        default: { return gray(h); }
    }
}

fn shade(uv: vec2<f32>, px: vec2<i32>) -> vec4<f32> {
    let scale = max(i32(P(0u)), 1);
    let stretch_i = clamp(i32(P(1u)), 1, 4);
    let size = P(2u);
    let size_var = P(3u);
    let square = P(4u);
    let lump = P(5u);
    let tilt = P(6u);
    let dome = P(7u);
    let density = P(8u);
    let chinks = P(9u);
    let jitter = P(10u);
    let mode = u32(P(11u));
    let seed = u32(P(12u));
    let elong = P(13u);
    let packing = u32(P(14u));
    let joint = P(15u);
    if (packing == 1u) {
        return shade_packed(uv, scale, elong, size_var, square, dome, jitter, joint, mode, seed);
    }

    let stretch = f32(stretch_i);
    let gp = vec2<i32>(scale, scale * stretch_i);
    let g = uv * vec2<f32>(gp);
    let m = vec2<f32>(g.x, g.y / stretch);

    var hit = st_layer(m, gp, stretch, size, size_var, square, lump, tilt, dome, density, jitter,
                       elong, seed, 0u, 1.0);
    if (chinks > 0.0) {
        let c = st_layer(m * 2.0, gp * 2, stretch, size * 0.9, size_var, square, lump, tilt, dome,
                         chinks, jitter, elong * 0.5, seed, 1u, 0.55);
        // chinks fill the gaps and tuck under a stone's rim, never sit inside its face
        let free = hit.h <= 0.0 || hit.d > 0.8;
        if (free && c.h > 0.0 && c.d < hit.d) {
            hit = Hit(c.h, c.d, c.id, min(hit.d, c.d2));
        } else if (free && c.d < hit.d2) {
            hit.d2 = c.d;
        }
    }
    // the joint between two overlapping stones, as between any two stones in a wall
    var h = hit.h;
    if (hit.d2 < 1.0) {
        h = hit.h * mix(0.12, 1.0, smoothstep(0.0, 0.12, hit.d2 - hit.d));
    }
    switch mode {
        case 1u: { return gray(select(0.0, 1.0, h > 0.12)); }
        case 2u: { return gray(hit.id); }
        case 3u: { return gray(select(0.0, 1.0 - hit.d, hit.h > 0.0)); }
        default: { return gray(h); }
    }
}
