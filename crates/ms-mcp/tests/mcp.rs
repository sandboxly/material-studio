use ms_graph::{Document, Graph, NodeId, ParamValue};
use ms_mcp::link::{AppLink, Listener};
use ms_mcp::ops::{auto_layout, edit_graph, graph_from_value, node_types};
use serde_json::{json, Value};
use std::sync::Arc;

fn edit(doc: &mut Document, ops: Value) -> Result<Value, String> {
    doc.edit(|g| edit_graph(g, ops.as_array().unwrap()))
}

#[test]
fn a_material_can_be_built_in_one_undo_step() {
    let mut doc = Document::new(Graph::default());
    let r = edit(&mut doc, json!([
        {"op": "add", "kind": "perlin", "ref": "noise", "params": {"scale": 8, "seed": 3}},
        {"op": "add", "kind": "output", "ref": "rough", "params": {"channel": "roughness"}},
        {"op": "add", "kind": "output", "ref": "ao", "params": {"channel": "ao"}},
        {"op": "connect", "from": "noise", "to": "rough"},
        {"op": "connect", "from": "noise", "to": "ao", "port": "input"},
        {"op": "resolution", "size": 512},
    ])).unwrap();
    let g = &doc.graph;
    let noise = NodeId(r["added"]["noise"].as_u64().unwrap());
    let rough = NodeId(r["added"]["rough"].as_u64().unwrap());
    assert_eq!(g.nodes.len(), 3);
    assert_eq!(g.input_of(rough, "input"), Some(noise));
    assert_eq!(g.node(rough).unwrap().params["channel"], ParamValue::Int(2));
    assert_eq!(g.node(NodeId(r["added"]["ao"].as_u64().unwrap())).unwrap().params["channel"], ParamValue::Int(4));
    assert_eq!(g.node(noise).unwrap().params["scale"], ParamValue::Int(8));
    assert_eq!(g.resolution, 512);
    // Placed right of their input, without overlapping each other.
    let (n, r1) = (g.node(noise).unwrap().pos, g.node(rough).unwrap().pos);
    assert!(r1[0] > n[0]);
    let ys: Vec<f32> = g.nodes.iter().filter(|n| n.kind == "output").map(|n| n.pos[1]).collect();
    assert!((ys[0] - ys[1]).abs() >= 150.0, "{ys:?}");
    assert!(doc.undo());
    assert!(doc.graph.nodes.is_empty());
    assert!(!doc.can_undo());
}

#[test]
fn a_failing_operation_changes_nothing_and_says_which_failed() {
    let mut doc = Document::new(Graph::default());
    edit(&mut doc, json!([{"op": "add", "kind": "perlin"}])).unwrap();
    let before = doc.graph.clone();
    for (ops, expect) in [
        (json!([{"op": "add", "kind": "perlin"}, {"op": "set", "node": 1, "params": {"scale": 999}}]), "Operation 2 (set)"),
        (json!([{"op": "set", "node": 1, "params": {"size": 3}}]), "parameters are: scale, octaves"),
        (json!([{"op": "add", "kind": "nope"}]), "no node type `nope`"),
        (json!([{"op": "connect", "from": "x", "to": 1}]), "no node was added with ref `x`"),
        (json!([{"op": "add", "kind": "blend", "ref": "b"}, {"op": "connect", "from": 1, "to": "b"}]), "give `port`"),
        (json!([{"op": "set", "node": 1, "params": {"octaves": 2.5}}]), "whole number"),
        (json!([{"op": "remove", "node": 42}]), "node 42 does not exist"),
        (json!([{"op": "resolution", "size": 1000}]), "power of two"),
    ] {
        let e = edit(&mut doc, ops).unwrap_err();
        assert!(e.contains(expect), "{e}");
        assert_eq!(doc.graph, before);
    }
}

#[test]
fn cycles_are_refused() {
    let mut doc = Document::new(Graph::default());
    let e = edit(&mut doc, json!([
        {"op": "add", "kind": "invert", "ref": "a"},
        {"op": "add", "kind": "invert", "ref": "b"},
        {"op": "connect", "from": "a", "to": "b"},
        {"op": "connect", "from": "b", "to": "a"},
    ])).unwrap_err();
    assert!(e.contains("Operation 4") && e.contains("loop"), "{e}");
    assert!(doc.graph.nodes.is_empty());
}

#[test]
fn parameter_values_are_converted() {
    let mut doc = Document::new(Graph::default());
    edit(&mut doc, json!([
        {"op": "add", "kind": "uniform_color", "ref": "c", "params": {"color": "#ff8000"}},
        {"op": "add", "kind": "gradient_map", "ref": "m", "params": {"ramp": [
            {"pos": 1.0, "color": "#ffffff"}, {"pos": 0.0, "color": [0, 0, 0]}]}},
        {"op": "add", "kind": "voronoi", "ref": "v", "params": {"mode": "edges", "jitter": 1}},
    ])).unwrap();
    let p = |id: u64, k: &str| doc.graph.node(NodeId(id)).unwrap().params[k].clone();
    assert_eq!(p(1, "color"), ParamValue::Color([1.0, 128.0 / 255.0, 0.0, 1.0]));
    match p(2, "ramp") {
        ParamValue::Gradient(s) => assert_eq!((s[0].pos, s[1].color), (0.0, [1.0; 3])),
        other => panic!("{other:?}"),
    }
    assert_eq!(p(3, "mode"), ParamValue::Int(1));
    assert_eq!(p(3, "jitter"), ParamValue::Float(1.0));
    edit(&mut doc, json!([{"op": "set", "node": 3, "params": {"mode": null}}])).unwrap();
    assert!(!doc.graph.node(NodeId(3)).unwrap().params.contains_key("mode"));
}

#[test]
fn auto_layout_puts_sources_left_and_outputs_last() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/flat-sawn-oak.msgraph")).unwrap();
    let mut g = Graph::from_json(&text).unwrap();
    auto_layout(&mut g);
    let max_x = g.nodes.iter().map(|n| n.pos[0]).fold(0.0, f32::max);
    for n in &g.nodes {
        if n.kind == "output" {
            assert_eq!(n.pos[0], max_x);
        }
        for e in g.edges.iter().filter(|e| e.to == n.id) {
            assert!(g.node(e.from).unwrap().pos[0] < n.pos[0]);
        }
        for m in &g.nodes {
            assert!(m.id == n.id || m.pos != n.pos, "{:?} and {:?} overlap", m.id, n.id);
        }
    }
}

#[test]
fn replace_graph_fills_in_what_an_agent_leaves_out() {
    let current = Graph::default();
    let g = graph_from_value(&current, &json!({
        "nodes": [{"id": 4, "kind": "perlin", "pos": [0, 0]}, {"id": 7, "kind": "output", "pos": [200, 0]}],
        "edges": [{"from": 4, "to": 7, "to_port": "input"}],
    })).unwrap();
    assert_eq!((g.next_id, g.resolution), (8, current.resolution));
    let e = graph_from_value(&current, &json!({"nodes": [{"id": 1, "kind": "perlin", "pos": [0, 0], "params": {"scale": 500}}]})).unwrap_err();
    assert!(e.contains("scale"), "{e}");
    let e = graph_from_value(&current, &json!({"nodes": [{"id": 1, "kind": "perlin", "pos": [0, 0]}, {"id": 1, "kind": "perlin", "pos": [0, 0]}]})).unwrap_err();
    assert!(e.contains("used twice"), "{e}");
}

#[test]
fn node_types_can_be_filtered() {
    let all = node_types(None, None);
    let gens = node_types(Some("generators"), None);
    assert!(gens.as_array().unwrap().len() < all.as_array().unwrap().len());
    let one = node_types(None, Some(vec!["perlin".into()]));
    assert_eq!(one.as_array().unwrap().len(), 1);
    assert_eq!(one[0]["params"][0]["name"], "scale");
}

#[test]
fn the_subsurface_channel_is_listed_settable_and_viewable() {
    let out = node_types(None, Some(vec!["output".into()]));
    let options = out[0]["params"][0]["options"].as_array().unwrap();
    assert_eq!(options.last().unwrap(), "Subsurface", "{options:?}");
    let get_image = ms_mcp::tools::list().into_iter().find(|t| t["name"] == "get_image").unwrap();
    let channels = &get_image["inputSchema"]["properties"]["channel"]["enum"];
    assert!(channels.as_array().unwrap().iter().any(|c| c == "subsurface"), "{channels}");
    // edit_graph takes the channel by its id.
    let mut doc = Document::default();
    edit(&mut doc, json!([{"op": "add", "kind": "output", "ref": "o", "params": {"channel": "subsurface"}}])).unwrap();
    assert_eq!(doc.graph.nodes[0].channel(), Some(ms_graph::Channel::Subsurface));
}

#[test]
fn link_needs_the_token_and_reconnects_after_the_app_restarts() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = dir.path().join("mcp-endpoint.json");
    let handler: ms_mcp::link::Handler = Arc::new(|tool, args| json!({"content": [{"type": "text", "text": format!("{tool} {args}")}]}));
    let first = Listener::start_at(Some(endpoint.clone()), handler.clone()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&endpoint).unwrap().permissions().mode() & 0o777, 0o600);
    }

    // Without the token, the app answers nothing useful.
    let mut s = std::net::TcpStream::connect(("127.0.0.1", first.port)).unwrap();
    use std::io::{BufRead, Write};
    s.write_all(b"{\"token\":\"guess\"}\n{\"id\":1,\"tool\":\"x\"}\n").unwrap();
    let mut lines = std::io::BufReader::new(s).lines();
    assert!(lines.next().unwrap().unwrap().contains("wrong token"));
    assert!(lines.next().is_none());

    let mut link = AppLink::new(Some(endpoint.clone()), None);
    assert_eq!(link.call("get_document", json!({"a": 1}))["content"][0]["text"], "get_document {\"a\":1}");

    // The app quits: its endpoint file goes, and calls say the app is not running.
    drop(first);
    assert!(!endpoint.exists());
    let r = link.call("get_document", json!({}));
    assert_eq!(r["isError"], true);
    assert!(r["content"][0]["text"].as_str().unwrap().contains("not running"), "{r}");

    // It starts again on a new port, and the same link finds it.
    let _second = Listener::start_at(Some(endpoint.clone()), handler).unwrap();
    assert_eq!(link.call("undo", json!({}))["content"][0]["text"], "undo {}");
}
