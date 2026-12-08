use ms_graph::*;
use std::collections::BTreeMap;

fn chain() -> (Graph, NodeId, NodeId, NodeId) {
    let mut g = Graph::default();
    let a = g.add_node("perlin", [0.0, 0.0]).unwrap();
    let b = g.add_node("invert", [0.0, 0.0]).unwrap();
    let c = g.add_node("output", [0.0, 0.0]).unwrap();
    g.connect(a, b, "input").unwrap();
    g.connect(b, c, "input").unwrap();
    (g, a, b, c)
}

#[test]
fn every_def_is_well_formed() {
    let mut seen = std::collections::HashSet::new();
    for d in all_defs() {
        assert!(seen.insert(d.kind), "duplicate kind {}", d.kind);
        assert!(d.passes >= 1);
        for (i, p) in d.params.iter().enumerate() {
            assert!(d.params[..i].iter().all(|o| o.name != p.name), "{}.{}", d.kind, p.name);
        }
        // Every def must fit the 128-float uniform block in the engine.
        let mut g = Graph::default();
        let id = g.add_node(d.kind, [0.0, 0.0]).unwrap();
        assert!(g.node(id).unwrap().packed_params().len() <= 128, "{}", d.kind);
    }
}

#[test]
fn rejects_cycle_and_self_loop_without_changing_graph() {
    let (mut g, a, b, _) = chain();
    let before = g.clone();
    assert_eq!(g.connect(b, b, "input"), Err(GraphError::Cycle));
    let d = g.add_node("invert", [0.0, 0.0]).unwrap();
    g.connect(b, d, "input").unwrap();
    let before2 = g.clone();
    assert_eq!(g.connect(d, b, "input"), Err(GraphError::Cycle));
    assert_eq!(g, before2);
    assert_ne!(g, before);
    assert!(g.input_of(b, "input") == Some(a));
}

#[test]
fn input_has_single_source() {
    let (mut g, _, b, _) = chain();
    let n = g.add_node("uniform_gray", [0.0, 0.0]).unwrap();
    g.connect(n, b, "input").unwrap();
    assert_eq!(g.input_of(b, "input"), Some(n));
    assert_eq!(g.edges.iter().filter(|e| e.to == b).count(), 1);
}

#[test]
fn rejects_bad_ports_and_output_as_source() {
    let (mut g, a, b, c) = chain();
    assert!(matches!(g.connect(a, b, "nope"), Err(GraphError::MissingPort(..))));
    assert!(matches!(g.connect(c, b, "input"), Err(GraphError::NoOutput(..))));
    assert!(matches!(g.connect(NodeId(999), b, "input"), Err(GraphError::MissingNode(..))));
}

#[test]
fn topo_order_puts_dependencies_first() {
    let (g, a, b, c) = chain();
    assert_eq!(g.topo_order().unwrap(), vec![a, b, c]);
}

#[test]
fn remove_node_removes_its_edges() {
    let (mut g, _, b, _) = chain();
    g.remove_node(b);
    assert!(g.edges.is_empty());
    assert!(g.validate().is_ok());
}

#[test]
fn json_round_trip() {
    let (mut g, a, _, _) = chain();
    let n = g.node_mut(a).unwrap();
    n.params.insert("scale".into(), ParamValue::Int(9));
    n.params.insert("persistence".into(), ParamValue::Float(0.25));
    let m = g.add_node("gradient_map", [1.0, 2.0]).unwrap();
    g.node_mut(m).unwrap().params.insert(
        "ramp".into(),
        ParamValue::Gradient(vec![GradientStop { pos: 0.0, color: [1.0, 0.0, 0.0] }]),
    );
    let back = Graph::from_json(&g.to_json()).unwrap();
    assert_eq!(g, back);
}

#[test]
fn from_json_rejects_damaged_files() {
    let (g, _, _, _) = chain();
    let edit = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut v: serde_json::Value = serde_json::from_str(&g.to_json()).unwrap();
        f(&mut v);
        Graph::from_json(&v.to_string())
    };
    assert!(matches!(Graph::from_json("{nope"), Err(GraphError::Parse(_))));
    assert_eq!(edit(&|v| v["version"] = 99.into()), Err(GraphError::BadVersion(99)));
    assert_eq!(edit(&|v| v["resolution"] = 1000.into()), Err(GraphError::BadResolution(1000)));
    assert!(matches!(edit(&|v| v["nodes"][0]["kind"] = "x".into()), Err(GraphError::UnknownKind(_))));
    assert!(matches!(edit(&|v| v["edges"][0]["from"] = 77.into()), Err(GraphError::MissingNode(_))));
    // A cycle written by hand must be caught even though connect() can't create one.
    assert_eq!(
        edit(&|v| {
            let e = serde_json::json!({"from": 2, "to": 1, "to_port": "input"});
            v["nodes"][0]["kind"] = "invert".into();
            v["edges"].as_array_mut().unwrap().push(e);
        }),
        Err(GraphError::Cycle)
    );
}

#[test]
fn packed_params_clamps_and_defaults() {
    let mut params = BTreeMap::new();
    params.insert("scale".to_string(), ParamValue::Int(100000));
    params.insert("persistence".to_string(), ParamValue::Color([0.0; 4])); // wrong type
    let n = Node { id: NodeId(1), kind: "perlin".into(), pos: [0.0, 0.0], params };
    // Stretch was added last, so the earlier slots, and files saved before it, are unchanged.
    assert_eq!(n.packed_params(), vec![64.0, 5.0, 0.5, 0.0, 1.0]);
}

#[test]
fn gradient_packing_is_sorted_and_fixed_size() {
    let mut params = BTreeMap::new();
    params.insert("ramp".to_string(), ParamValue::Gradient(vec![
        GradientStop { pos: 1.0, color: [1.0, 1.0, 1.0] },
        GradientStop { pos: 0.0, color: [0.5, 0.0, 0.0] },
    ]));
    let n = Node { id: NodeId(1), kind: "gradient_map".into(), pos: [0.0, 0.0], params };
    let p = n.packed_params();
    assert_eq!(p.len(), 4 + 8 * 4);
    assert_eq!(p[0], 2.0);
    assert_eq!(&p[4..8], &[0.0, 0.5, 0.0, 0.0]);
}

#[test]
fn output_for_is_deterministic_with_duplicates() {
    let mut g = Graph::default();
    let a = g.add_node("output", [0.0, 0.0]).unwrap();
    let _b = g.add_node("output", [0.0, 0.0]).unwrap();
    assert_eq!(g.output_for(Channel::BaseColor).unwrap().id, a);
    assert!(g.output_for(Channel::Normal).is_none());
}

#[test]
fn undo_redo_and_merge() {
    let mut d = Document::new(Graph::default());
    let id = d.edit(|g| g.add_node("perlin", [0.0, 0.0])).unwrap();
    assert!(d.can_undo());
    for v in [0.1, 0.2, 0.3] {
        d.edit_merged("slider", |g| {
            g.node_mut(id).unwrap().params.insert("persistence".into(), ParamValue::Float(v));
        });
    }
    d.end_merge();
    d.edit_merged("slider", |g| {
        g.node_mut(id).unwrap().params.insert("persistence".into(), ParamValue::Float(0.9));
    });
    d.undo(); // back to 0.3: end_merge split the two drags
    assert_eq!(d.graph.node(id).unwrap().params["persistence"], ParamValue::Float(0.3));
    d.undo(); // the whole first drag is one step
    assert!(d.graph.node(id).unwrap().params.get("persistence").is_none());
    d.redo();
    assert_eq!(d.graph.node(id).unwrap().params["persistence"], ParamValue::Float(0.3));
    d.undo();
    d.undo();
    assert!(d.graph.nodes.is_empty());
    assert!(!d.undo());
}

#[test]
fn failed_or_noop_edits_leave_no_history() {
    let mut d = Document::new(Graph::default());
    let r: Result<(), GraphError> = d.edit(|g| {
        g.add_node("perlin", [0.0, 0.0])?;
        Err(GraphError::Cycle)
    });
    assert!(r.is_err());
    assert!(d.graph.nodes.is_empty(), "failed edit must roll back");
    assert!(!d.can_undo());
    let _: Result<(), GraphError> = d.edit(|_| Ok(()));
    assert!(!d.can_undo());
}

#[test]
fn new_edit_clears_redo() {
    let mut d = Document::new(Graph::default());
    d.edit(|g| g.add_node("perlin", [0.0, 0.0])).unwrap();
    d.undo();
    assert!(d.can_redo());
    d.edit(|g| g.add_node("voronoi", [0.0, 0.0])).unwrap();
    assert!(!d.can_redo());
}

#[test]
fn text_params_round_trip_and_are_not_packed() {
    let mut g = Graph::default();
    let id = g.add_node("image", [0.0, 0.0]).unwrap();
    assert_eq!(g.node(id).unwrap().text("path"), "");
    let packed = g.node(id).unwrap().packed_params().len();
    g.node_mut(id).unwrap().params.insert("path".into(), ParamValue::Text("maps/ao.png".into()));
    assert_eq!(g.node(id).unwrap().packed_params().len(), packed, "text is not packed");
    let back = Graph::from_json(&g.to_json()).unwrap();
    assert_eq!(back.node(id).unwrap().text("path"), "maps/ao.png");
}

#[test]
fn image_paths_resolve_against_the_graph_folder() {
    let mut g = Graph::default();
    g.base_dir = Some("/a/b".into());
    assert_eq!(g.resolve_path("c.png"), std::path::PathBuf::from("/a/b/c.png"));
    assert_eq!(g.resolve_path("/x/c.png"), std::path::PathBuf::from("/x/c.png"));
    // Never saved: the folder belongs to where the file is, not to the graph.
    assert!(!g.to_json().contains("/a/b"));
}

#[test]
fn channel_table_is_in_enum_order_and_append_only() {
    for (i, info) in defs::CHANNELS.iter().enumerate() {
        assert_eq!(info.channel as usize, i, "{}", info.id);
        assert_eq!(Channel::from_index(i as u32), Some(info.channel));
    }
    // Saved documents store the index: these are pinned forever, new channels only append.
    let pinned = [
        (0, "albedo", true), (1, "normal", true), (2, "roughness", false), (3, "metallic", false),
        (4, "ao", false), (5, "height", false), (6, "emission", true), (7, "opacity", false),
        (8, "subsurface", true),
    ];
    for (i, id, color) in pinned {
        let c = Channel::from_index(i).unwrap();
        assert_eq!((c.id(), c.is_color()), (id, color));
    }
    let out = def("output").unwrap();
    let ParamKind::Enum { options, .. } = out.params[0].kind else { panic!() };
    assert_eq!(options.len(), Channel::ALL.len());
    assert_eq!(options[8], "Subsurface");
    assert_eq!(Channel::IDS[8], "subsurface");
}

/// A document saved before the subsurface channel existed loads with every output on the
/// channel it had, nothing on subsurface, and saves back unchanged.
#[test]
fn documents_from_before_subsurface_load_and_save_unchanged() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/flat-sawn-oak.msgraph");
    let text = std::fs::read_to_string(path).unwrap();
    let g = Graph::from_json(&text).unwrap();
    let mut channels: Vec<_> = g.nodes.iter().filter_map(|n| n.channel()).collect();
    channels.sort_by_key(|c| *c as usize);
    assert_eq!(
        channels,
        [Channel::BaseColor, Channel::Normal, Channel::Roughness, Channel::AmbientOcclusion, Channel::Height]
    );
    assert!(g.output_for(Channel::Subsurface).is_none());
    let again = g.to_json();
    let back = Graph::from_json(&again).unwrap();
    assert_eq!(back, g);
    assert_eq!(back.to_json(), again, "saving must be stable");
    // Every old channel index, written as the pre-subsurface app wrote it.
    let mut old = serde_json::json!({"version": 1, "name": "old", "resolution": 64, "next_id": 9,
        "nodes": [], "edges": []});
    for i in 0..8 {
        old["nodes"].as_array_mut().unwrap().push(serde_json::json!(
            {"id": i + 1, "kind": "output", "pos": [0.0, 0.0], "params": {"channel": i}}));
    }
    let g = Graph::from_json(&old.to_string()).unwrap();
    let got: Vec<_> = g.nodes.iter().map(|n| n.channel().unwrap()).collect();
    use Channel::*;
    assert_eq!(got, [BaseColor, Normal, Roughness, Metallic, AmbientOcclusion, Height, Emission, Opacity]);
    let resaved: serde_json::Value = serde_json::from_str(&g.to_json()).unwrap();
    assert_eq!(resaved["nodes"], old["nodes"]);
}
