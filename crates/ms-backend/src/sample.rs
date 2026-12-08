use ms_graph::{GradientStop, Graph, NodeId, ParamValue};

fn add(g: &mut Graph, kind: &str, x: f32, y: f32, params: &[(&str, ParamValue)]) -> NodeId {
    let id = g.add_node(kind, [x, y]).expect("sample uses known kinds");
    let n = g.node_mut(id).expect("just added");
    for (k, v) in params {
        n.params.insert((*k).to_string(), v.clone());
    }
    id
}

/// The graph a new document starts with: worn bricks driving every main PBR channel, so all
/// parts of the app show something meaningful straight away.
pub fn starter_graph() -> Graph {
    use ParamValue::{Float, Gradient, Int};
    let mut g = Graph { name: "worn-bricks".into(), ..Graph::default() };
    let bricks = add(&mut g, "bricks", 0.0, 120.0, &[("columns", Int(4)), ("rows", Int(10)), ("gap", Float(0.08)), ("bevel", Float(0.12))]);
    let noise = add(&mut g, "perlin", 0.0, 340.0, &[("scale", Int(6)), ("octaves", Int(6))]);
    let warp = add(&mut g, "warp", 190.0, 120.0, &[("intensity", Float(0.012))]);
    let grit = add(&mut g, "blend", 380.0, 230.0, &[("mode", Int(3)), ("opacity", Float(0.45))]);
    let ramp = add(&mut g, "gradient_map", 570.0, 0.0, &[("ramp", Gradient(vec![
        GradientStop { pos: 0.0, color: [0.11, 0.09, 0.08] },
        GradientStop { pos: 0.35, color: [0.36, 0.17, 0.12] },
        GradientStop { pos: 0.75, color: [0.62, 0.32, 0.22] },
        GradientStop { pos: 1.0, color: [0.78, 0.55, 0.42] },
    ]))]);
    let normal = add(&mut g, "normal_from_height", 570.0, 190.0, &[("strength", Float(6.0))]);
    let rough = add(&mut g, "levels", 570.0, 380.0, &[("out_low", Float(0.65)), ("out_high", Float(0.95))]);
    let ao = add(&mut g, "ao_from_height", 570.0, 570.0, &[]);
    let out = |g: &mut Graph, channel, y| add(g, "output", 760.0, y, &[("channel", Int(channel))]);
    let (o_base, o_norm, o_rough, o_ao) = (out(&mut g, 0, 0.0), out(&mut g, 1, 190.0), out(&mut g, 2, 380.0), out(&mut g, 4, 570.0));
    let edges = [
        (bricks, warp, "input"), (noise, warp, "warp"),
        (warp, grit, "background"), (noise, grit, "foreground"),
        (grit, ramp, "input"), (grit, normal, "height"), (grit, rough, "input"), (grit, ao, "height"),
        (ramp, o_base, "input"), (normal, o_norm, "input"), (rough, o_rough, "input"), (ao, o_ao, "input"),
    ];
    for (a, b, port) in edges {
        g.connect(a, b, port).expect("sample edges are valid");
    }
    g
}
