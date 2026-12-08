//! Graph edits requested by an agent. Pure functions on `Graph`, so they are tested without the
//! app; the app wraps them in one undo step.
use ms_graph::{def, Channel, GradientStop, Graph, Node, NodeId, ParamDef, ParamKind, ParamValue};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Canvas spacing between columns and rows. A node card is about 136 by 158.
const DX: f32 = 200.0;
const DY: f32 = 200.0;

/// Applies `ops` in order. On error the graph may be partly changed: callers run this inside
/// `Document::edit`, which restores it.
pub fn edit_graph(g: &mut Graph, ops: &[Value]) -> Result<Value, String> {
    let mut refs: BTreeMap<String, NodeId> = BTreeMap::new();
    let mut unplaced: Vec<NodeId> = Vec::new();
    let mut layout = false;
    for (i, op) in ops.iter().enumerate() {
        let name = op.get("op").and_then(Value::as_str).unwrap_or("?");
        apply(g, op, &mut refs, &mut unplaced, &mut layout)
            .map_err(|e| format!("Operation {} ({name}) failed, so nothing was changed: {e}", i + 1))?;
    }
    unplaced.retain(|id| g.node(*id).is_some());
    if layout {
        auto_layout(g);
    } else {
        place(g, &unplaced);
    }
    g.validate().map_err(|e| format!("The edit would leave an invalid graph, so nothing was changed: {e}"))?;
    Ok(json!({"added": refs, "nodes": g.nodes.len(), "connections": g.edges.len()}))
}

fn apply(
    g: &mut Graph,
    op: &Value,
    refs: &mut BTreeMap<String, NodeId>,
    unplaced: &mut Vec<NodeId>,
    layout: &mut bool,
) -> Result<(), String> {
    let o = op.as_object().ok_or("each operation must be an object")?;
    let node_arg = |key: &str| -> Result<NodeId, String> {
        let v = o.get(key).ok_or(format!("`{key}` is missing"))?;
        resolve(g, refs, v)
    };
    match o.get("op").and_then(Value::as_str).ok_or("`op` is missing")? {
        "add" => {
            let kind = o.get("kind").and_then(Value::as_str).ok_or("`kind` is missing")?;
            if def(kind).is_none() {
                return Err(format!("there is no node type `{kind}`; list_node_types shows them"));
            }
            let pos = match o.get("pos") {
                Some(p) => Some(pos(p)?),
                None => None,
            };
            let id = g.add_node(kind, pos.unwrap_or([0.0, 0.0])).map_err(|e| e.to_string())?;
            if pos.is_none() {
                unplaced.push(id);
            }
            if let Some(r) = o.get("ref") {
                let r = r.as_str().ok_or("`ref` must be a string")?;
                if refs.insert(r.to_string(), id).is_some() {
                    return Err(format!("ref `{r}` is used twice"));
                }
            }
            if let Some(p) = o.get("params") {
                set_params(g, id, p)?;
            }
        }
        "set" => {
            let id = node_arg("node")?;
            set_params(g, id, o.get("params").ok_or("`params` is missing")?)?;
        }
        "connect" => {
            let (from, to) = (node_arg("from")?, node_arg("to")?);
            let port = port(g, to, o.get("port"))?;
            g.connect(from, to, &port).map_err(|e| e.to_string())?;
        }
        "disconnect" => {
            let to = node_arg("to")?;
            let port = port(g, to, o.get("port"))?;
            g.disconnect(to, &port);
        }
        "remove" => {
            let id = node_arg("node")?;
            g.remove_node(id);
        }
        "move" => {
            let id = node_arg("node")?;
            let p = pos(o.get("pos").ok_or("`pos` is missing")?)?;
            g.node_mut(id).expect("resolved").pos = p;
            unplaced.retain(|n| *n != id);
        }
        "resolution" => {
            let size = o.get("size").and_then(Value::as_u64).ok_or("`size` must be a whole number")?;
            if !(16..=8192).contains(&size) || !size.is_power_of_two() {
                return Err(format!("size must be a power of two from 16 to 8192, not {size}"));
            }
            g.resolution = size as u32;
        }
        "rename" => {
            let name = o.get("name").and_then(Value::as_str).ok_or("`name` must be a string")?;
            g.name = name.to_string();
        }
        "auto_layout" => *layout = true,
        other => return Err(format!("unknown operation `{other}`")),
    }
    Ok(())
}

fn resolve(g: &Graph, refs: &BTreeMap<String, NodeId>, v: &Value) -> Result<NodeId, String> {
    let id = match v {
        Value::String(r) => *refs.get(r).ok_or(format!("no node was added with ref `{r}` before this operation"))?,
        v => NodeId(v.as_u64().ok_or("a node must be an id or a ref")?),
    };
    match g.node(id) {
        Some(_) => Ok(id),
        None => Err(format!("node {} does not exist", id.0)),
    }
}

fn pos(v: &Value) -> Result<[f32; 2], String> {
    match v.as_array().map(|a| a.iter().map(Value::as_f64).collect::<Option<Vec<_>>>()) {
        Some(Some(p)) if p.len() == 2 && p.iter().all(|f| f.is_finite()) => Ok([p[0] as f32, p[1] as f32]),
        _ => Err("`pos` must be [x, y]".into()),
    }
}

fn port(g: &Graph, to: NodeId, v: Option<&Value>) -> Result<String, String> {
    let node = g.node(to).expect("resolved");
    let inputs: Vec<&str> = node.def().map(|d| d.inputs.iter().map(|p| p.name).collect()).unwrap_or_default();
    match v.and_then(Value::as_str) {
        Some(p) if inputs.contains(&p) => Ok(p.to_string()),
        Some(p) => Err(format!("`{}` has no input `{p}`; its inputs are: {}", node.kind, list_or_none(&inputs))),
        None if inputs.len() == 1 => Ok(inputs[0].to_string()),
        None => Err(format!("give `port`; `{}` has the inputs: {}", node.kind, list_or_none(&inputs))),
    }
}

fn list_or_none(items: &[&str]) -> String {
    if items.is_empty() {
        "none".into()
    } else {
        items.join(", ")
    }
}

fn set_params(g: &mut Graph, id: NodeId, params: &Value) -> Result<(), String> {
    let params = params.as_object().ok_or("`params` must be an object")?;
    let node = g.node_mut(id).expect("resolved");
    let d = node.def().ok_or(format!("node {} has an unknown type", id.0))?;
    for (name, v) in params {
        let Some(p) = d.params.iter().find(|p| p.name == name) else {
            let names: Vec<&str> = d.params.iter().map(|p| p.name).collect();
            return Err(format!("`{}` has no parameter `{name}`; its parameters are: {}", d.kind, list_or_none(&names)));
        };
        if v.is_null() {
            node.params.remove(name);
        } else {
            let value = coerce(p, v).map_err(|e| format!("`{name}` {e}"))?;
            node.params.insert(name.clone(), value);
        }
    }
    Ok(())
}

/// Checks a JSON value against a parameter definition and converts it to what files store.
pub fn coerce(p: &ParamDef, v: &Value) -> Result<ParamValue, String> {
    let num = || v.as_f64().filter(|f| f.is_finite()).ok_or("must be a number".to_string());
    match p.kind {
        ParamKind::Float { min, max, .. } => {
            let f = num()? as f32;
            if f < min - 1e-6 || f > max + 1e-6 {
                return Err(format!("must be from {min} to {max}, not {f}"));
            }
            Ok(ParamValue::Float(f))
        }
        ParamKind::Int { min, max, .. } => {
            let f = num()?;
            if f.fract() != 0.0 {
                return Err(format!("must be a whole number, not {f}"));
            }
            if f < min as f64 || f > max as f64 {
                return Err(format!("must be from {min} to {max}, not {f}"));
            }
            Ok(ParamValue::Int(f as i32))
        }
        ParamKind::Bool { .. } => v.as_bool().map(ParamValue::Bool).ok_or("must be true or false".into()),
        ParamKind::Color { .. } => {
            let [r, g, b] = rgb(v)?;
            let a = v.as_array().and_then(|a| a.get(3)).and_then(Value::as_f64).unwrap_or(1.0) as f32;
            Ok(ParamValue::Color([r, g, b, a]))
        }
        ParamKind::Enum { options, .. } => {
            let i = match v {
                Value::String(s) => enum_index(p, options, s).ok_or(format!("must be one of: {}", options.join(", ")))?,
                v => v.as_u64().filter(|i| (*i as usize) < options.len()).ok_or(format!(
                    "must be an option name or an index below {}; options: {}",
                    options.len(),
                    options.join(", ")
                ))? as usize,
            };
            Ok(ParamValue::Int(i as i32))
        }
        ParamKind::Text { .. } => v.as_str().map(|s| ParamValue::Text(s.to_string())).ok_or("must be a string".into()),
        ParamKind::Gradient => {
            let stops = v.as_array().ok_or("must be a list of {pos, color} stops")?;
            if stops.is_empty() || stops.len() > ms_graph::graph::MAX_GRADIENT_STOPS {
                return Err(format!("must have 1 to {} stops", ms_graph::graph::MAX_GRADIENT_STOPS));
            }
            let mut out = Vec::new();
            for s in stops {
                let pos = s.get("pos").and_then(Value::as_f64).ok_or("stops need a numeric `pos`")? as f32;
                if !(0.0..=1.0).contains(&pos) {
                    return Err(format!("stop positions must be from 0 to 1, not {pos}"));
                }
                let color = rgb(s.get("color").ok_or("stops need a `color`")?)?;
                out.push(GradientStop { pos, color });
            }
            out.sort_by(|a, b| a.pos.total_cmp(&b.pos));
            Ok(ParamValue::Gradient(out))
        }
    }
}

fn enum_index(p: &ParamDef, options: &[&str], s: &str) -> Option<usize> {
    let norm = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    options.iter().position(|o| norm(o) == norm(s)).or_else(|| {
        // A material output's channel may also be given by its file name: albedo, ao, ...
        (p.name == "channel").then(|| Channel::ALL.iter().position(|c| c.id() == s)).flatten()
    })
}

/// `[r, g, b]` or `[r, g, b, a]` in 0..1, or `#rrggbb`.
fn rgb(v: &Value) -> Result<[f32; 3], String> {
    if let Some(s) = v.as_str() {
        let hex = s.strip_prefix('#').unwrap_or(s);
        let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
        return match (hex.len(), byte(0), byte(2), byte(4)) {
            (6 | 8, Some(r), Some(g), Some(b)) => Ok([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]),
            _ => Err(format!("color `{s}` is not #rrggbb")),
        };
    }
    let a = v.as_array().ok_or("colors are [r, g, b] in 0..1 or \"#rrggbb\"")?;
    let c: Option<Vec<f32>> = a.iter().map(|x| x.as_f64().map(|f| f as f32)).collect();
    match c {
        Some(c) if (3..=4).contains(&c.len()) && c.iter().all(|x| (0.0..=1.0).contains(x)) => Ok([c[0], c[1], c[2]]),
        _ => Err("colors are [r, g, b] or [r, g, b, a] with values from 0 to 1, or \"#rrggbb\"".into()),
    }
}

/// Whether a node at `p` would cover a node that already has its place.
fn overlaps(g: &Graph, id: NodeId, p: [f32; 2], pending: &HashSet<NodeId>) -> bool {
    g.nodes.iter().any(|n| n.id != id && !pending.contains(&n.id) && (n.pos[0] - p[0]).abs() < DX * 0.85 && (n.pos[1] - p[1]).abs() < DY * 0.9)
}

/// Puts each new node right of its inputs, or left of the existing nodes it feeds, then moves
/// it down until it overlaps nothing. Nodes wired to nothing go right of everything.
fn place(g: &mut Graph, new: &[NodeId]) {
    let order = g.topo_order().unwrap_or_else(|_| g.nodes.iter().map(|n| n.id).collect());
    let mut pending: HashSet<NodeId> = new.iter().copied().collect();
    let edges = g.edges.clone();
    let right = g.nodes.iter().filter(|n| !pending.contains(&n.id)).map(|n| n.pos[0] + DX).fold(0.0, f32::max);
    let mean = |v: &[[f32; 2]]| v.iter().map(|p| p[1]).sum::<f32>() / v.len() as f32;
    // Topological order, so a node's inputs always have their place first.
    for id in order {
        if !pending.contains(&id) {
            continue;
        }
        let placed = |n: &NodeId| !pending.contains(n);
        let ins: Vec<[f32; 2]> = edges.iter().filter(|e| e.to == id && placed(&e.from)).map(|e| g.node(e.from).unwrap().pos).collect();
        let outs: Vec<[f32; 2]> = edges.iter().filter(|e| e.from == id && placed(&e.to)).map(|e| g.node(e.to).unwrap().pos).collect();
        let mut p = if !ins.is_empty() {
            [ins.iter().map(|p| p[0]).fold(f32::MIN, f32::max) + DX, mean(&ins)]
        } else if !outs.is_empty() {
            [outs.iter().map(|p| p[0]).fold(f32::MAX, f32::min) - DX, mean(&outs)]
        } else {
            [right, 0.0]
        };
        pending.remove(&id);
        while overlaps(g, id, p, &pending) {
            p[1] += DY;
        }
        g.node_mut(id).expect("exists").pos = p;
    }
}

/// Columns by longest path from the inputs, with material outputs in the last column. Rows are
/// ordered by the rows of connected nodes, to keep wires short and uncrossed.
pub fn auto_layout(g: &mut Graph) {
    let Ok(order) = g.topo_order() else { return };
    let mut col: HashMap<NodeId, usize> = HashMap::new();
    for id in &order {
        let c = g.edges.iter().filter(|e| e.to == *id).map(|e| col[&e.from] + 1).max().unwrap_or(0);
        col.insert(*id, c);
    }
    let last = col.values().copied().max().unwrap_or(0);
    for n in &g.nodes {
        if n.kind == "output" {
            col.insert(n.id, last.max(1));
        }
    }
    let ncols = col.values().copied().max().unwrap_or(0) + 1;
    let mut columns: Vec<Vec<NodeId>> = vec![Vec::new(); ncols];
    for id in &order {
        columns[col[id]].push(*id);
    }
    let mut row: HashMap<NodeId, f32> = HashMap::new();
    let assign = |c: &[NodeId], row: &mut HashMap<NodeId, f32>| {
        for (i, id) in c.iter().enumerate() {
            row.insert(*id, i as f32);
        }
    };
    for c in &columns {
        assign(c, &mut row);
    }
    let bary = |id: NodeId, row: &HashMap<NodeId, f32>, upstream: bool| -> Option<f32> {
        let rows: Vec<f32> = g
            .edges
            .iter()
            .filter_map(|e| if upstream { (e.to == id).then_some(e.from) } else { (e.from == id).then_some(e.to) })
            .map(|n| row[&n])
            .collect();
        (!rows.is_empty()).then(|| rows.iter().sum::<f32>() / rows.len() as f32)
    };
    // Alternate sweeps: by inputs left to right, then by consumers right to left.
    for sweep in 0..4 {
        let upstream = sweep % 2 == 0;
        let idx: Vec<usize> = if upstream { (1..ncols).collect() } else { (0..ncols.saturating_sub(1)).rev().collect() };
        for c in idx {
            let mut keyed: Vec<(f32, NodeId)> =
                columns[c].iter().map(|id| (bary(*id, &row, upstream).unwrap_or(row[id]), *id)).collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            columns[c] = keyed.into_iter().map(|(_, id)| id).collect();
            assign(&columns[c], &mut row);
        }
    }
    let tallest = columns.iter().map(Vec::len).max().unwrap_or(0) as f32;
    for (c, ids) in columns.iter().enumerate() {
        let top = (tallest - ids.len() as f32) * DY / 2.0;
        for (r, id) in ids.iter().enumerate() {
            g.node_mut(*id).expect("exists").pos = [c as f32 * DX, top + r as f32 * DY];
        }
    }
}

/// The node catalogue, optionally filtered.
pub fn node_types(category: Option<&str>, kinds: Option<Vec<String>>) -> Value {
    let all: Value = serde_json::from_str(&ms_backend::catalogue::catalogue_json()).expect("catalogue is JSON");
    let keep = |d: &Value| {
        category.is_none_or(|c| d["category"].as_str().is_some_and(|dc| dc.eq_ignore_ascii_case(c)))
            && kinds.as_ref().is_none_or(|k| k.iter().any(|k| d["kind"] == k.as_str()))
    };
    Value::Array(all.as_array().expect("catalogue is a list").iter().filter(|d| keep(d)).cloned().collect())
}

/// A graph from an agent, which may leave out the fields a person would not think about.
pub fn graph_from_value(current: &Graph, v: &Value) -> Result<Graph, String> {
    let mut m: Map<String, Value> = v.as_object().ok_or("`graph` must be an object")?.clone();
    m.entry("version").or_insert(json!(ms_graph::graph::FORMAT_VERSION));
    m.entry("name").or_insert(json!(current.name));
    m.entry("resolution").or_insert(json!(current.resolution));
    m.entry("edges").or_insert(json!([]));
    let max_id = m.get("nodes").and_then(Value::as_array).into_iter().flatten().filter_map(|n| n["id"].as_u64()).max().unwrap_or(0);
    let next = m.get("next_id").and_then(Value::as_u64).unwrap_or(0).max(max_id + 1);
    m.insert("next_id".into(), json!(next));
    let g: Graph = serde_json::from_value(Value::Object(m)).map_err(|e| format!("The graph could not be read: {e}"))?;
    let mut ids = HashSet::new();
    if let Some(n) = g.nodes.iter().find(|n| !ids.insert(n.id)) {
        return Err(format!("Node id {} is used twice.", n.id.0));
    }
    for n in &g.nodes {
        check_params(n)?;
    }
    g.validate().map_err(|e| format!("The graph is not valid: {e}"))?;
    Ok(g)
}

fn check_params(n: &Node) -> Result<(), String> {
    let Some(d) = n.def() else { return Ok(()) }; // validate() reports unknown kinds.
    for (name, v) in &n.params {
        let p = d.params.iter().find(|p| p.name == name).ok_or(format!("Node {} (`{}`) has no parameter `{name}`.", n.id.0, n.kind))?;
        let as_json = serde_json::to_value(v).expect("params serialize");
        coerce(p, &as_json).map_err(|e| format!("Node {} (`{}`): `{name}` {e}", n.id.0, n.kind))?;
    }
    Ok(())
}
