use ms_engine::*;
use ms_graph::*;
use std::sync::{Mutex, OnceLock};

const RES: u32 = 64;

/// One engine per test binary: creating a device per test is slow and can hit driver limits.
fn engine() -> std::sync::MutexGuard<'static, Engine> {
    static E: OnceLock<Mutex<Engine>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(Engine::new().expect("tests need a GPU adapter")))
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

fn graph() -> Graph {
    Graph { resolution: RES, ..Graph::default() }
}

fn add(g: &mut Graph, kind: &str, params: &[(&str, ParamValue)]) -> NodeId {
    let id = g.add_node(kind, [0.0, 0.0]).unwrap();
    let n = g.node_mut(id).unwrap();
    for (k, v) in params {
        n.params.insert(k.to_string(), v.clone());
    }
    id
}

fn gray(g: &mut Graph, v: f32) -> NodeId {
    add(g, "uniform_gray", &[("value", ParamValue::Float(v))])
}

fn eval_at(g: &Graph, id: NodeId, x: u32, y: u32) -> [f32; 4] {
    let mut e = engine();
    e.evaluate(g).unwrap();
    e.read(id).unwrap().at(x, y)
}

fn close(a: f32, b: f32, what: &str) {
    assert!((a - b).abs() < 0.01, "{what}: got {a}, expected {b}");
}

/// Mean jump across the wrap seam must be comparable to the mean jump between neighbours.
/// A pattern that does not tile has a seam jump far larger than its interior jumps.
fn assert_tiles(img: &ImageF32, name: &str) {
    let (w, h) = (img.width, img.height);
    let (mut interior, mut seam, mut ni, mut ns) = (0.0, 0.0, 0.0f32, 0.0f32);
    for y in 0..h {
        for x in 0..w {
            let v = img.at(x, y)[0];
            let dx = (v - img.at((x + 1) % w, y)[0]).abs();
            let dy = (v - img.at(x, (y + 1) % h)[0]).abs();
            if x + 1 == w { seam += dx; ns += 1.0 } else { interior += dx; ni += 1.0 }
            if y + 1 == h { seam += dy; ns += 1.0 } else { interior += dy; ni += 1.0 }
        }
    }
    let (i, s) = (interior / ni, seam / ns);
    assert!(s <= i * 2.5 + 0.01, "{name} does not tile: seam {s:.4} vs interior {i:.4}");
}

#[test]
fn every_node_kind_has_a_shader_and_runs() {
    for d in all_defs() {
        if d.kind == "output" {
            continue;
        }
        assert!(Engine::has_shader(d.kind), "missing shader for {}", d.kind);
        let mut g = graph();
        let n = add(&mut g, d.kind, &[]);
        let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
        assert!(img.rgba.iter().flatten().all(|v| v.is_finite()), "{} produced NaN/inf", d.kind);
    }
}

#[test]
fn generators_tile() {
    let cases: &[(&str, &[(&str, ParamValue)])] = &[
        ("perlin", &[]),
        ("perlin", &[("scale", ParamValue::Int(3)), ("octaves", ParamValue::Int(1))]),
        ("voronoi", &[]),
        ("voronoi", &[("mode", ParamValue::Int(1))]),
        ("gradient", &[]),
        ("checker", &[("tiles", ParamValue::Int(3))]),
        // Flat bricks with mortar: both sides of the seam are mortar, so the metric applies.
        ("bricks", &[("variation", ParamValue::Float(0.0))]),
        ("cracks", &[("mode", ParamValue::Int(3))]),
        ("cracks", &[("mode", ParamValue::Int(3)), ("stretch", ParamValue::Int(3))]),
        ("cracks", &[("mode", ParamValue::Int(3)), ("style", ParamValue::Int(1)), ("stretch", ParamValue::Int(2))]),
        ("stones", &[]),
        ("stones", &[("packing", ParamValue::Int(1))]),
        ("stones", &[("packing", ParamValue::Int(1)), ("elongation", ParamValue::Float(0.6)), ("mode", ParamValue::Int(2))]),
        ("stones", &[("stretch", ParamValue::Int(2)), ("mode", ParamValue::Int(2))]),
        ("stones", &[("density", ParamValue::Float(0.2)), ("chinks", ParamValue::Float(0.0)), ("lumpiness", ParamValue::Float(1.6))]),
    ];
    for (kind, params) in cases {
        let mut g = Graph { resolution: 256, ..Graph::default() };
        let n = add(&mut g, kind, params);
        let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
        if *kind == "checker" {
            // Hard edges everywhere, so compare the wrap edge pattern directly.
            assert_ne!(img.at(0, 0)[0], img.at(255, 0)[0], "checker must alternate across the seam");
            continue;
        }
        assert_tiles(&img, kind);
    }
}

#[test]
fn bricks_continue_across_the_seam() {
    // 5 rows rounds up to 6 so the alternating offset survives the vertical wrap.
    const R: u32 = 256;
    let mut g = Graph { resolution: R, ..Graph::default() };
    let n = add(&mut g, "bricks", &[
        ("columns", ParamValue::Int(4)),
        ("rows", ParamValue::Int(5)),
        ("offset", ParamValue::Float(0.5)),
        ("gap", ParamValue::Float(0.04)),
        ("bevel", ParamValue::Float(0.0)),
        ("variation", ParamValue::Float(1.0)),
    ]);
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
    let row_h = R / 6; // 42px, rounded down; only used to pick a y inside each row
    let (first_row, last_row) = (row_h / 2, R - row_h / 2);
    // Row 0 has mortar at the seam; the odd last row has a brick running across it...
    assert!(img.at(0, first_row)[0] < 0.01, "row 0 should start on mortar");
    let (l, r) = (img.at(0, last_row)[0], img.at(R - 1, last_row)[0]);
    assert!(l > 0.01, "last row should be mid-brick at the seam");
    // ...and both halves of that brick must be the same brick, with the same height.
    assert_eq!(l, r, "brick split by the seam has mismatched heights");
    // The alternation holds across the wrap: mortar in row 0 falls mid-brick in the last row.
    let mortar_x = R / 4;
    assert!(img.at(mortar_x, first_row)[0] < 0.01);
    assert!(img.at(mortar_x, last_row)[0] > 0.01);
}

#[test]
fn seed_changes_output_and_is_deterministic() {
    for kind in ["perlin", "voronoi", "bricks"] {
        let render = |seed| {
            let mut g = graph();
            let n = add(&mut g, kind, &[("seed", ParamValue::Int(seed))]);
            let mut e = engine();
            e.evaluate(&g).unwrap();
            e.read(n).unwrap().rgba
        };
        let a = render(1);
        assert_ne!(a, render(2), "{kind}: seed had no effect");
        assert_eq!(a, render(1), "{kind}: not deterministic");
    }
}

#[test]
fn perlin_has_useful_range() {
    let mut g = Graph { resolution: 256, ..Graph::default() };
    let n = add(&mut g, "perlin", &[]);
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
    let vals: Vec<f32> = img.rgba.iter().map(|p| p[0]).collect();
    let (min, max) = vals.iter().fold((1f32, 0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    let mean = vals.iter().sum::<f32>() / vals.len() as f32;
    assert!(max - min > 0.4, "range too small: {min}..{max}");
    close(mean, 0.5, "mean");
}

#[test]
fn invert_and_unconnected_defaults() {
    let mut g = graph();
    let a = gray(&mut g, 0.25);
    let i = add(&mut g, "invert", &[]);
    g.connect(a, i, "input").unwrap();
    close(eval_at(&g, i, 5, 5)[0], 0.75, "invert");
    g.disconnect(i, "input");
    close(eval_at(&g, i, 5, 5)[0], 1.0, "invert of default black");
}

#[test]
fn levels_maps_range_and_gamma() {
    let mut g = graph();
    let a = gray(&mut g, 0.5);
    let l = add(&mut g, "levels", &[
        ("in_low", ParamValue::Float(0.25)),
        ("in_high", ParamValue::Float(0.75)),
        ("out_low", ParamValue::Float(0.2)),
        ("out_high", ParamValue::Float(0.4)),
    ]);
    g.connect(a, l, "input").unwrap();
    close(eval_at(&g, l, 1, 1)[0], 0.3, "levels");
    g.node_mut(l).unwrap().params.insert("gamma".into(), ParamValue::Float(2.0));
    close(eval_at(&g, l, 1, 1)[0], 0.2 + 0.2 * 0.5f32.powf(0.5), "levels gamma");
}

#[test]
fn blend_modes_match_formulas() {
    let (f, b) = (0.6f32, 0.25f32);
    let cases = [
        (0, f),
        (1, f + b),
        (2, 0.0), // b - f clamps
        (3, f * b),
        (4, 1.0 - (1.0 - b) * (1.0 - f)),
        (5, 2.0 * b * f),
        (6, b),
        (7, f),
    ];
    for (mode, want) in cases {
        let mut g = graph();
        let fg = gray(&mut g, f);
        let bg = gray(&mut g, b);
        let n = add(&mut g, "blend", &[("mode", ParamValue::Int(mode))]);
        g.connect(fg, n, "foreground").unwrap();
        g.connect(bg, n, "background").unwrap();
        close(eval_at(&g, n, 3, 3)[0], want, &format!("blend mode {mode}"));
    }
}

#[test]
fn blend_mask_and_opacity() {
    let mut g = graph();
    let fg = gray(&mut g, 1.0);
    let bg = gray(&mut g, 0.0);
    let mask = gray(&mut g, 0.5);
    let n = add(&mut g, "blend", &[("opacity", ParamValue::Float(0.5))]);
    g.connect(fg, n, "foreground").unwrap();
    g.connect(bg, n, "background").unwrap();
    g.connect(mask, n, "mask").unwrap();
    close(eval_at(&g, n, 3, 3)[0], 0.25, "mask * opacity");
}

#[test]
fn normal_map_uses_godot_convention() {
    // Height rising with x and with image row: expect a normal leaning -X and +Y.
    let check = |axis: i32, idx: usize, positive: bool| {
        let mut g = Graph { resolution: 256, ..Graph::default() };
        let h = add(&mut g, "gradient", &[("axis", ParamValue::Int(axis)), ("mirror", ParamValue::Bool(false))]);
        let n = add(&mut g, "normal_from_height", &[]);
        g.connect(h, n, "height").unwrap();
        let p = eval_at(&g, n, 128, 128);
        assert_eq!(p[idx] > 0.5, positive, "axis {axis}: {p:?}");
        assert!(p[2] > 0.5, "z must point out of the surface: {p:?}");
        let v = [p[0] * 2.0 - 1.0, p[1] * 2.0 - 1.0, p[2] * 2.0 - 1.0];
        close((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(), 1.0, "unit length");
    };
    check(0, 0, false);
    check(1, 1, true);
}

#[test]
fn flat_height_gives_flat_normal() {
    let mut g = graph();
    let h = gray(&mut g, 0.5);
    let n = add(&mut g, "normal_from_height", &[]);
    g.connect(h, n, "height").unwrap();
    let p = eval_at(&g, n, 9, 9);
    close(p[0], 0.5, "x");
    close(p[1], 0.5, "y");
    close(p[2], 1.0, "z");
}

#[test]
fn blur_preserves_mean_and_smooths_across_the_seam() {
    let mut g = Graph { resolution: 128, ..Graph::default() };
    // Cells are 8px wide, well inside the 12.8px blur radius.
    let c = add(&mut g, "checker", &[("tiles", ParamValue::Int(8))]);
    let b = add(&mut g, "blur", &[("radius", ParamValue::Float(10.0))]);
    g.connect(c, b, "input").unwrap();
    let (src, out) = { let mut e = engine(); e.evaluate(&g).unwrap(); (e.read(c).unwrap(), e.read(b).unwrap()) };
    let mean = |i: &ImageF32| i.rgba.iter().map(|p| p[0]).sum::<f32>() / i.rgba.len() as f32;
    close(mean(&out), mean(&src), "blur mean");
    let spread = out.rgba.iter().map(|p| p[0]).fold(0f32, |m, v| m.max((v - 0.5).abs()));
    assert!(spread < 0.1, "blur left hard extremes: {spread}");
    assert_tiles(&out, "blur");
}

#[test]
fn zero_blur_is_identity() {
    let mut g = graph();
    let c = add(&mut g, "perlin", &[]);
    let b = add(&mut g, "blur", &[("radius", ParamValue::Float(0.0))]);
    g.connect(c, b, "input").unwrap();
    let mut e = engine();
    e.evaluate(&g).unwrap();
    assert_eq!(e.read(c).unwrap().rgba, e.read(b).unwrap().rgba);
}

#[test]
fn gradient_map_interpolates() {
    let mut g = graph();
    let a = gray(&mut g, 0.5);
    let m = add(&mut g, "gradient_map", &[("ramp", ParamValue::Gradient(vec![
        GradientStop { pos: 0.0, color: [1.0, 0.0, 0.0] },
        GradientStop { pos: 1.0, color: [0.0, 0.0, 1.0] },
    ]))]);
    g.connect(a, m, "input").unwrap();
    let p = eval_at(&g, m, 2, 2);
    close(p[0], 0.5, "r");
    close(p[1], 0.0, "g");
    close(p[2], 0.5, "b");
}

#[test]
fn hsl_identity_and_hue_shift() {
    let mut g = graph();
    let c = add(&mut g, "uniform_color", &[("color", ParamValue::Color([0.8, 0.2, 0.2, 1.0]))]);
    let h = add(&mut g, "hsl", &[]);
    g.connect(c, h, "input").unwrap();
    let p = eval_at(&g, h, 0, 0);
    close(p[0], 0.8, "r");
    close(p[1], 0.2, "g");
    g.node_mut(h).unwrap().params.insert("hue".into(), ParamValue::Float(1.0 / 3.0));
    let p = eval_at(&g, h, 0, 0);
    assert!(p[1] > p[0] && p[1] > p[2], "red + 1/3 hue should be green: {p:?}");
}

#[test]
fn color_to_gray_port_uses_luminance() {
    let mut g = graph();
    let c = add(&mut g, "uniform_color", &[("color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]))]);
    let m = add(&mut g, "gradient_map", &[]);
    g.connect(c, m, "input").unwrap();
    close(eval_at(&g, m, 0, 0)[0], 0.2126, "luminance");
}

#[test]
fn output_converts_only_gray_channels() {
    let mut g = graph();
    let c = add(&mut g, "uniform_color", &[("color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]))]);
    let base = add(&mut g, "output", &[("channel", ParamValue::Int(0))]);
    let rough = add(&mut g, "output", &[("channel", ParamValue::Int(2))]);
    // Subsurface (index 8) is a colour map: its hue is the colour light takes through it.
    let sss = add(&mut g, "output", &[("channel", ParamValue::Int(8))]);
    g.connect(c, base, "input").unwrap();
    g.connect(c, rough, "input").unwrap();
    g.connect(c, sss, "input").unwrap();
    let mut e = engine();
    e.evaluate(&g).unwrap();
    assert_eq!(e.read(base).unwrap().at(0, 0)[0], 1.0);
    close(e.read(rough).unwrap().at(0, 0)[1], 0.2126, "roughness luminance");
    assert_eq!(e.read(sss).unwrap().at(0, 0)[..3], [1.0, 0.0, 0.0], "subsurface keeps its colour");
}

#[test]
fn only_downstream_nodes_rerun() {
    // Isolated engine so counts aren't affected by textures from other tests.
    let mut e = Engine::new().unwrap();
    let mut g = graph();
    let a = add(&mut g, "perlin", &[]);
    let b = add(&mut g, "voronoi", &[]);
    let inv = add(&mut g, "invert", &[]);
    g.connect(a, inv, "input").unwrap();
    assert_eq!(e.evaluate(&g).unwrap(), EvalStats { executed: 3, reused: 0 });
    assert_eq!(e.evaluate(&g).unwrap(), EvalStats { executed: 0, reused: 3 });
    g.node_mut(a).unwrap().params.insert("scale".into(), ParamValue::Int(5));
    assert_eq!(e.evaluate(&g).unwrap(), EvalStats { executed: 2, reused: 1 });
    g.node_mut(b).unwrap().pos = [10.0, 10.0]; // moving a node isn't a content change
    assert_eq!(e.evaluate(&g).unwrap(), EvalStats { executed: 0, reused: 3 });
}

#[test]
fn identical_nodes_share_a_texture_and_removed_nodes_free_memory() {
    let mut e = Engine::new().unwrap();
    let mut g = graph();
    let a = add(&mut g, "perlin", &[]);
    add(&mut g, "perlin", &[]);
    let one = (RES as u64) * (RES as u64) * 8;
    assert_eq!(e.evaluate(&g).unwrap(), EvalStats { executed: 1, reused: 1 });
    assert_eq!(e.cache_bytes(), one);
    g.remove_node(a);
    g.remove_node(NodeId(2));
    e.evaluate(&g).unwrap();
    assert_eq!(e.cache_bytes(), 0);
}

#[test]
fn resolution_change_produces_new_size() {
    let mut e = Engine::new().unwrap();
    let mut g = graph();
    let a = add(&mut g, "perlin", &[]);
    e.evaluate(&g).unwrap();
    assert_eq!(e.read(a).unwrap().width, RES);
    g.resolution = 128;
    e.evaluate(&g).unwrap();
    assert_eq!(e.read(a).unwrap().width, 128);
}

#[test]
fn thumbnail_averages_source() {
    let mut e = Engine::new().unwrap();
    let mut g = Graph { resolution: 256, ..Graph::default() };
    let a = add(&mut g, "uniform_gray", &[("value", ParamValue::Float(0.5))]);
    e.evaluate(&g).unwrap();
    let t = e.read_thumbnail(a, 32).unwrap();
    assert_eq!((t.width, t.height, t.rgba.len()), (32, 32, 32 * 32 * 4));
    assert!((t.rgba[0] as i32 - 128).abs() <= 1);
}

#[test]
fn unevaluated_read_is_an_error_and_unconnected_output_has_no_image() {
    let mut e = Engine::new().unwrap();
    let mut g = graph();
    let o = add(&mut g, "output", &[]);
    e.evaluate(&g).unwrap();
    assert!(matches!(e.read(o), Err(EngineError::NotEvaluated(_))));
    assert!(matches!(e.read(NodeId(999)), Err(EngineError::NotEvaluated(_))));
}

#[test]
fn invalid_graph_is_rejected() {
    let mut e = Engine::new().unwrap();
    let g = Graph { resolution: 100, ..Graph::default() };
    assert!(matches!(e.evaluate(&g), Err(EngineError::Graph(_))));
}

#[test]
fn perlin_stretch_elongates_along_x_and_tiles() {
    let mut g = Graph { resolution: 256, ..Graph::default() };
    let n = add(&mut g, "perlin", &[("scale", ParamValue::Int(4)), ("stretch", ParamValue::Int(8))]);
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
    let (mut along, mut across) = (0.0f32, 0.0f32);
    for y in 0..255 {
        for x in 0..255 {
            along += (img.at(x + 1, y)[0] - img.at(x, y)[0]).abs();
            across += (img.at(x, y + 1)[0] - img.at(x, y)[0]).abs();
        }
    }
    assert!(across > along * 4.0, "features should be long in X: across {across} vs along {along}");
    assert_tiles(&img, "stretched perlin");
}

#[test]
fn perlin_without_stretch_is_unchanged() {
    // Graphs saved before the parameter existed must look the same.
    let render = |params: &[(&str, ParamValue)]| {
        let mut g = graph();
        let n = add(&mut g, "perlin", params);
        let mut e = engine();
        e.evaluate(&g).unwrap();
        e.read(n).unwrap().rgba
    };
    assert_eq!(render(&[]), render(&[("stretch", ParamValue::Int(1))]));
}

#[test]
fn bands_repeat_the_input() {
    let mut g = graph();
    let a = gray(&mut g, 0.3);
    let b = add(&mut g, "bands", &[("count", ParamValue::Float(2.0))]);
    g.connect(a, b, "input").unwrap();
    close(eval_at(&g, b, 5, 5)[0], 0.6, "fract(0.3 * 2)");
    g.node_mut(b).unwrap().params.insert("offset".into(), ParamValue::Float(0.5));
    close(eval_at(&g, b, 5, 5)[0], 0.1, "fract(0.3 * 2 + 0.5)");
}

#[test]
fn bands_of_a_gradient_tile_and_are_antialiased() {
    const R: u32 = 256;
    let mut g = Graph { resolution: R, ..Graph::default() };
    let grad = add(&mut g, "gradient", &[("mirror", ParamValue::Bool(false))]);
    // Half a pixel of offset puts every band edge through the middle of a pixel. (An edge on
    // a pixel boundary is correctly a clean step.)
    let offset = 0.5 / R as f32 * 8.0;
    let b = add(&mut g, "bands", &[("count", ParamValue::Float(8.0)), ("offset", ParamValue::Float(offset))]);
    g.connect(grad, b, "input").unwrap();
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(b).unwrap() };
    // Every row, seam included, must equal fract() averaged over the pixel's footprint.
    let w = 8.0 / R as f32;
    let integral = |x: f32| x.floor() * 0.5 + x.fract() * x.fract() * 0.5;
    for y in 0..R {
        let v = (y as f32 + 0.5) / R as f32 * 8.0 + offset;
        let expected = (integral(v + w / 2.0) - integral(v - w / 2.0)) / w;
        let got = img.at(0, y)[0];
        assert!((got - expected).abs() < 0.01, "row {y}: got {got}, expected {expected}");
    }
    // So an edge through a pixel's middle shows as a mid value, not a jump from 1 to 0.
    assert!((0..R).any(|y| (img.at(0, y)[0] - 0.5).abs() < 0.05));
}

/// Example materials shipped in `examples/` must load, evaluate and tile.
#[test]
fn example_materials_evaluate_and_tile() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "msgraph") {
            continue;
        }
        seen += 1;
        let mut g = Graph::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
        g.resolution = 512; // Patterns are defined relative to the tile, not in pixels.
        let outputs: Vec<NodeId> = g.nodes.iter().filter(|n| n.kind == "output").map(|n| n.id).collect();
        // Band patterns, and warps of them (a warped sawtooth is still a sawtooth).
        let is_bands = |id: NodeId| g.nodes.iter().any(|n| n.id == id && n.kind == "bands");
        let bands: Vec<NodeId> = g.nodes.iter()
            .filter(|n| n.kind == "bands"
                || n.kind == "warp" && g.edges.iter().any(|e| e.to == n.id && e.to_port == "input" && is_bands(e.from)))
            .map(|n| n.id)
            .collect();
        assert!(!outputs.is_empty(), "{}: no material outputs", path.display());
        let mut e = engine();
        e.evaluate(&g).unwrap();
        for id in outputs {
            let img = e.read(id).unwrap();
            assert!(img.rgba.iter().flatten().all(|v| v.is_finite()), "{}: NaN/inf", path.display());
            assert_tiles(&img, &format!("{} output {}", path.display(), id.0));
        }
        // A band count that doesn't tile shifts every band by a fraction at the seam. In the
        // final maps that is easily lost in texture detail, but the phase itself shows it.
        for id in bands {
            assert_phase_tiles(&e.read(id).unwrap(), &format!("{} bands {}", path.display(), id.0));
        }
    }
    assert!(seen > 0, "no examples found in {}", dir.display());
}

/// Like `assert_tiles`, per axis, for a sawtooth: differences are taken around the circle, so
/// the normal drop from 1 to 0 at each band edge does not count as a jump.
fn assert_phase_tiles(img: &ImageF32, name: &str) {
    let (w, h) = (img.width, img.height);
    let step = |a: f32, b: f32| { let d = a - b; (d - d.round()).abs() };
    let (mut ix, mut iy, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for y in 0..h {
        for x in 0..w {
            let v = img.at(x, y)[0];
            let (dx, dy) = (step(v, img.at((x + 1) % w, y)[0]), step(v, img.at(x, (y + 1) % h)[0]));
            if x + 1 == w { sx += dx } else { ix += dx }
            if y + 1 == h { sy += dy } else { iy += dy }
        }
    }
    let (ix, iy) = (ix / (h * (w - 1)) as f32, iy / (w * (h - 1)) as f32);
    let (sx, sy) = (sx / h as f32, sy / w as f32);
    assert!(sx <= ix * 2.0 + 0.01, "{name} has a seam in X: {sx:.4} vs {ix:.4}");
    assert!(sy <= iy * 2.0 + 0.01, "{name} has a seam in Y: {sy:.4} vs {iy:.4}");
}

/// Writes a 16-bit RGBA PNG whose red is x / (w - 1) and green y / (h - 1).
fn write_ramp_png(path: &std::path::Path, w: u32, h: u32) {
    let mut data = Vec::new();
    for y in 0..h {
        for x in 0..w {
            for v in [x * 65535 / (w - 1), y * 65535 / (h - 1), 0, 65535] {
                data.extend_from_slice(&(v as u16).to_be_bytes());
            }
        }
    }
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Sixteen);
    enc.write_header().unwrap().write_image_data(&data).unwrap();
}

#[test]
fn image_input_reads_a_png_relative_to_the_graph_and_resamples_it() {
    let dir = std::env::temp_dir().join(format!("ms-image-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    write_ramp_png(&dir.join("ramp.png"), 32, 32);
    let mut g = graph();
    g.base_dir = Some(dir.clone());
    let red = add(&mut g, "image", &[("path", ParamValue::Text("ramp.png".into())), ("channel", ParamValue::Int(1)),
        ("filter", ParamValue::Int(1))]);
    let rgba = add(&mut g, "image", &[("path", ParamValue::Text("ramp.png".into()))]);
    let (r, c) = {
        let mut e = engine();
        e.evaluate(&g).unwrap();
        (e.read(red).unwrap(), e.read(rgba).unwrap())
    };
    // 32 px upsampled to 64 with nearest: texel 10 is source texel 5.
    close(r.at(10, 40)[0], 5.0 / 31.0, "red channel, nearest");
    close(r.at(10, 40)[1], 5.0 / 31.0, "a channel is gray");
    // Bilinear, 2x: output row 33 sits a quarter of the way from source row 16 to 17. (It
    // wraps like every sampler here, so a tiling image stays tiling.)
    close(c.at(0, 33)[1], 16.25 / 31.0, "green, bilinear");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_input_without_a_path_is_black_and_a_missing_file_is_an_error() {
    let mut g = graph();
    let n = add(&mut g, "image", &[]);
    close(eval_at(&g, n, 3, 3)[0], 0.0, "empty path");
    g.node_mut(n).unwrap().params.insert("path".into(), ParamValue::Text("/nonexistent/x.png".into()));
    let err = engine().evaluate(&g).unwrap_err();
    assert!(matches!(err, EngineError::Image(..)), "{err}");
}

#[test]
fn uv_remap_samples_at_the_coordinates_map() {
    let mut g = graph();
    // The source: a horizontal ramp. The coordinates: x taken from a vertical ramp, so the
    // remapped image runs down instead of across.
    let src = add(&mut g, "gradient", &[("axis", ParamValue::Int(0)), ("mirror", ParamValue::Bool(false))]);
    let down = add(&mut g, "gradient", &[("axis", ParamValue::Int(1)), ("mirror", ParamValue::Bool(false))]);
    let coords = add(&mut g, "combine", &[]);
    g.connect(down, coords, "red").unwrap();
    let r = add(&mut g, "uv_remap", &[]);
    g.connect(src, r, "input").unwrap();
    g.connect(coords, r, "coords").unwrap();
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(r).unwrap() };
    assert!(img.at(5, 10)[0] < img.at(5, 50)[0], "remapped ramp runs down");
    close(img.at(5, 32)[0], img.at(60, 32)[0], "and is constant across");
}

#[test]
fn flake_scars_tile_and_have_ridges() {
    for mode in [0, 1] {
        let mut g = Graph { resolution: 256, ..Graph::default() };
        let n = add(&mut g, "flake_scars", &[("mode", ParamValue::Int(mode))]);
        let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
        if mode == 0 {
            assert_tiles(&img, "flake_scars");
            let (lo, hi) = img.rgba.iter().fold((1.0f32, 0.0f32), |(a, b), p| (a.min(p[0]), b.max(p[0])));
            assert!(hi - lo > 0.3, "flake scars span {lo}..{hi}");
        }
    }
    let mut g = Graph { resolution: 256, ..Graph::default() };
    let n = add(&mut g, "flake_scars", &[("mode", ParamValue::Int(2))]);
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
    let ridge = img.rgba.iter().filter(|p| p[0] > 0.5).count() as f32 / img.rgba.len() as f32;
    assert!(ridge > 0.02 && ridge < 0.4, "ridge share {ridge}");
}

/// A normal packed as a colour (OpenGL tangent space, 0..1).
fn packed(n: [f32; 3]) -> ParamValue {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    ParamValue::Color([n[0] / l * 0.5 + 0.5, n[1] / l * 0.5 + 0.5, n[2] / l * 0.5 + 0.5, 1.0])
}

/// normal_blend over two uniform normals, read at one texel, unpacked.
fn blend_normals(base: Option<[f32; 3]>, detail: [f32; 3], strength: f32) -> [f32; 3] {
    let mut g = graph();
    let n = add(&mut g, "normal_blend", &[("strength", ParamValue::Float(strength))]);
    if let Some(b) = base {
        let b = add(&mut g, "uniform_color", &[("color", packed(b))]);
        g.connect(b, n, "base").unwrap();
    }
    let d = add(&mut g, "uniform_color", &[("color", packed(detail))]);
    g.connect(d, n, "detail").unwrap();
    let c = eval_at(&g, n, 7, 9);
    [c[0] * 2.0 - 1.0, c[1] * 2.0 - 1.0, c[2] * 2.0 - 1.0]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / l, v[1] / l, v[2] / l]
}

/// Reoriented normal mapping on the CPU, the reference (and the formula Langsommar's
/// tools/furniture/workbench_normals.py used before this node).
fn rnm(b: [f32; 3], d: [f32; 3]) -> [f32; 3] {
    let b = norm(b);
    let d = norm(d);
    let t = [b[0], b[1], b[2] + 1.0];
    let u = [-d[0], -d[1], d[2]];
    let k = (t[0] * u[0] + t[1] * u[1] + t[2] * u[2]) / t[2];
    norm([t[0] * k - u[0], t[1] * k - u[1], t[2] * k - u[2]])
}

fn close3(a: [f32; 3], b: [f32; 3], what: &str) {
    for i in 0..3 {
        close(a[i], b[i], what);
    }
}

#[test]
fn normal_blend_keeps_either_side_when_the_other_is_flat() {
    let tilted = [0.35, -0.2, 1.0];
    close3(blend_normals(Some(tilted), [0.0, 0.0, 1.0], 1.0), norm(tilted), "flat detail: the base");
    close3(blend_normals(Some([0.0, 0.0, 1.0]), tilted, 1.0), norm(tilted), "flat base: the detail");
    close3(blend_normals(Some(tilted), [0.4, 0.3, 1.0], 0.0), norm(tilted), "strength 0: the base");
}

#[test]
fn normal_blend_is_reoriented_normal_mapping() {
    let (b, d) = ([0.5, 0.1, 1.0], [-0.1, 0.3, 1.0]);
    close3(blend_normals(Some(b), d, 1.0), rnm(b, d), "rnm");
    // a detail on a steep base is turned with it, not added: the result leans past the base
    let r = blend_normals(Some([0.9, 0.0, 1.0]), [0.3, 0.0, 1.0], 1.0);
    assert!(r[0] > norm([0.9, 0.0, 1.0])[0], "leans further than the base: {r:?}");
    // strength 2 doubles the detail's tilt before the blend
    close3(blend_normals(Some(b), d, 2.0), rnm(b, [d[0] * 2.0, d[1] * 2.0, d[2]]), "strength 2");
}

#[test]
fn normal_blend_takes_the_detail_where_the_bake_never_reached() {
    let d = [0.25, 0.15, 1.0];
    // unconnected base (gray 0.5: z 0) and a black texel (z -1) are both gaps in the bake
    close3(blend_normals(None, d, 1.0), norm(d), "no base");
    let mut g = graph();
    let n = add(&mut g, "normal_blend", &[]);
    let black = add(&mut g, "uniform_color", &[("color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]))]);
    let det = add(&mut g, "uniform_color", &[("color", packed(d))]);
    g.connect(black, n, "base").unwrap();
    g.connect(det, n, "detail").unwrap();
    let c = eval_at(&g, n, 3, 3);
    close3([c[0] * 2.0 - 1.0, c[1] * 2.0 - 1.0, c[2] * 2.0 - 1.0], norm(d), "black base");
}

#[test]
fn normal_blend_of_tiling_normals_tiles() {
    let mut g = Graph { resolution: 128, ..Graph::default() };
    let h1 = add(&mut g, "perlin", &[]);
    let h2 = add(&mut g, "voronoi", &[]);
    let n1 = add(&mut g, "normal_from_height", &[]);
    let n2 = add(&mut g, "normal_from_height", &[]);
    g.connect(h1, n1, "height").unwrap();
    g.connect(h2, n2, "height").unwrap();
    let n = add(&mut g, "normal_blend", &[]);
    g.connect(n1, n, "base").unwrap();
    g.connect(n2, n, "detail").unwrap();
    let img = { let mut e = engine(); e.evaluate(&g).unwrap(); e.read(n).unwrap() };
    assert_tiles(&img, "normal_blend");
}
