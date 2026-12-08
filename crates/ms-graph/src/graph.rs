use crate::defs::{def, Channel, NodeDef, ParamKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    pub pos: f32,
    pub color: [f32; 3],
}

/// Max gradient stops; bounded by the shader's uniform block.
pub const MAX_GRADIENT_STOPS: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Int(i32),
    Float(f32),
    Color([f32; 4]),
    Gradient(Vec<GradientStop>),
    Text(String),
}

impl ParamValue {
    /// Coerce a stored value to what the definition expects. Hand-edited or older files may
    /// hold an int where a float is expected because JSON does not distinguish them.
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            ParamValue::Float(v) => Some(*v),
            ParamValue::Int(v) => Some(*v as f32),
            _ => None,
        }
    }
    pub fn as_i32(&self) -> Option<i32> {
        match self {
            ParamValue::Int(v) => Some(*v),
            ParamValue::Float(v) => Some(v.round() as i32),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub kind: String,
    pub pos: [f32; 2],
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

impl Node {
    pub fn def(&self) -> Option<&'static NodeDef> {
        def(&self.kind)
    }

    /// Uniform data in definition order. Missing or mistyped values use the default, and
    /// out-of-range values are clamped so a damaged file cannot reach the shader.
    pub fn packed_params(&self) -> Vec<f32> {
        let mut out = Vec::new();
        let Some(d) = self.def() else { return out };
        for p in d.params {
            let v = self.params.get(p.name);
            match p.kind {
                ParamKind::Float { min, max, default } => {
                    out.push(v.and_then(|v| v.as_f32()).unwrap_or(default).clamp(min, max))
                }
                ParamKind::Int { min, max, default } => {
                    out.push(v.and_then(|v| v.as_i32()).unwrap_or(default).clamp(min, max) as f32)
                }
                ParamKind::Bool { default } => {
                    let b = matches!(v, Some(ParamValue::Bool(true)))
                        || (default && !matches!(v, Some(ParamValue::Bool(false))));
                    out.push(if b { 1.0 } else { 0.0 })
                }
                ParamKind::Enum { options, default } => {
                    let last = options.len().saturating_sub(1) as i32;
                    out.push(v.and_then(|v| v.as_i32()).unwrap_or(default as i32).clamp(0, last) as f32)
                }
                ParamKind::Color { default } => {
                    let c = match v {
                        Some(ParamValue::Color(c)) => *c,
                        _ => default,
                    };
                    out.extend_from_slice(&c);
                }
                ParamKind::Gradient => pack_gradient(v, &mut out),
                ParamKind::Text { .. } => {}
            }
        }
        out
    }

    /// A text parameter (a file path), or its default.
    pub fn text(&self, name: &str) -> String {
        let default = self.def().and_then(|d| d.params.iter().find(|p| p.name == name)).and_then(|p| match p.kind {
            ParamKind::Text { default } => Some(default),
            _ => None,
        });
        match self.params.get(name) {
            Some(ParamValue::Text(s)) => s.clone(),
            _ => default.unwrap_or_default().to_string(),
        }
    }

    /// The channel a material output node writes.
    pub fn channel(&self) -> Option<Channel> {
        if self.kind != "output" {
            return None;
        }
        let i = self.params.get("channel").and_then(|v| v.as_i32()).unwrap_or(0);
        Channel::from_index(i.max(0) as u32)
    }
}

/// Layout: stop count, 3 floats padding, then `MAX_GRADIENT_STOPS` of `[pos, r, g, b]`.
fn pack_gradient(v: Option<&ParamValue>, out: &mut Vec<f32>) {
    let fallback = [
        GradientStop { pos: 0.0, color: [0.0; 3] },
        GradientStop { pos: 1.0, color: [1.0; 3] },
    ];
    let mut stops: Vec<GradientStop> = match v {
        Some(ParamValue::Gradient(s)) if !s.is_empty() => s.clone(),
        _ => fallback.to_vec(),
    };
    stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
    stops.truncate(MAX_GRADIENT_STOPS);
    out.extend_from_slice(&[stops.len() as f32, 0.0, 0.0, 0.0]);
    for i in 0..MAX_GRADIENT_STOPS {
        let s = stops.get(i).unwrap_or(stops.last().unwrap());
        out.extend_from_slice(&[s.pos, s.color[0], s.color[1], s.color[2]]);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Edge {
    pub from: NodeId,
    pub to: NodeId,
    pub to_port: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GraphError {
    #[error("unknown node type `{0}`")]
    UnknownKind(String),
    #[error("node {0:?} does not exist")]
    MissingNode(NodeId),
    #[error("node `{0}` has no input `{1}`")]
    MissingPort(String, String),
    #[error("node `{0}` has no output")]
    NoOutput(String),
    #[error("That connection would create a loop, so it was not made.")]
    Cycle,
    #[error("graph resolution must be a power of two between 16 and 8192, got {0}")]
    BadResolution(u32),
    #[error("graph file format version {0} is not supported")]
    BadVersion(u32),
    #[error("graph file could not be read: {0}")]
    Parse(String),
}

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    pub version: u32,
    pub name: String,
    pub resolution: u32,
    pub next_id: u64,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// The folder of the file the graph was read from or saved to, where an image input's
    /// relative path is read from. Never saved: a graph moved with its maps keeps working.
    #[serde(skip)]
    pub base_dir: Option<std::path::PathBuf>,
}

impl Default for Graph {
    fn default() -> Self {
        Graph {
            version: FORMAT_VERSION,
            name: "material".into(),
            resolution: 1024,
            next_id: 1,
            nodes: vec![],
            edges: vec![],
            base_dir: None,
        }
    }
}

impl Graph {
    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    pub fn add_node(&mut self, kind: &str, pos: [f32; 2]) -> Result<NodeId, GraphError> {
        if def(kind).is_none() {
            return Err(GraphError::UnknownKind(kind.into()));
        }
        let id = NodeId(self.next_id);
        self.next_id += 1;
        self.nodes.push(Node { id, kind: kind.into(), pos, params: BTreeMap::new() });
        Ok(id)
    }

    pub fn remove_node(&mut self, id: NodeId) {
        self.nodes.retain(|n| n.id != id);
        self.edges.retain(|e| e.from != id && e.to != id);
    }

    /// Connect `from`'s output to an input. An input has one source, so an existing
    /// connection to that input is replaced. Rejects anything that would create a cycle
    /// and leaves the graph unchanged.
    pub fn connect(&mut self, from: NodeId, to: NodeId, to_port: &str) -> Result<(), GraphError> {
        let src = self.node(from).ok_or(GraphError::MissingNode(from))?;
        let sdef = src.def().ok_or_else(|| GraphError::UnknownKind(src.kind.clone()))?;
        if sdef.output.is_none() {
            return Err(GraphError::NoOutput(src.kind.clone()));
        }
        let dst = self.node(to).ok_or(GraphError::MissingNode(to))?;
        let ddef = dst.def().ok_or_else(|| GraphError::UnknownKind(dst.kind.clone()))?;
        if !ddef.inputs.iter().any(|p| p.name == to_port) {
            return Err(GraphError::MissingPort(dst.kind.clone(), to_port.into()));
        }
        if from == to || self.reaches(to, from) {
            return Err(GraphError::Cycle);
        }
        self.edges.retain(|e| !(e.to == to && e.to_port == to_port));
        self.edges.push(Edge { from, to, to_port: to_port.into() });
        Ok(())
    }

    pub fn disconnect(&mut self, to: NodeId, to_port: &str) {
        self.edges.retain(|e| !(e.to == to && e.to_port == to_port));
    }

    /// True if following edges forward from `start` reaches `target`.
    fn reaches(&self, start: NodeId, target: NodeId) -> bool {
        let mut seen = HashSet::new();
        let mut stack = vec![start];
        while let Some(n) = stack.pop() {
            if n == target {
                return true;
            }
            if seen.insert(n) {
                stack.extend(self.edges.iter().filter(|e| e.from == n).map(|e| e.to));
            }
        }
        false
    }

    pub fn input_of(&self, to: NodeId, port: &str) -> Option<NodeId> {
        self.edges.iter().find(|e| e.to == to && e.to_port == port).map(|e| e.from)
    }

    /// Dependency order (Kahn), stable by node id. Errors if the graph has a cycle, which
    /// can only come from a hand-edited file because `connect` refuses to make one.
    pub fn topo_order(&self) -> Result<Vec<NodeId>, GraphError> {
        let mut indegree: HashMap<NodeId, usize> = self.nodes.iter().map(|n| (n.id, 0)).collect();
        for e in &self.edges {
            *indegree.get_mut(&e.to).ok_or(GraphError::MissingNode(e.to))? += 1;
            if !indegree.contains_key(&e.from) {
                return Err(GraphError::MissingNode(e.from));
            }
        }
        let mut ready: Vec<NodeId> = indegree.iter().filter(|(_, d)| **d == 0).map(|(n, _)| *n).collect();
        ready.sort();
        let mut queue: VecDeque<NodeId> = ready.into();
        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(n) = queue.pop_front() {
            order.push(n);
            let mut next: Vec<NodeId> = Vec::new();
            for e in self.edges.iter().filter(|e| e.from == n) {
                let d = indegree.get_mut(&e.to).unwrap();
                *d -= 1;
                if *d == 0 {
                    next.push(e.to);
                }
            }
            next.sort();
            queue.extend(next);
        }
        if order.len() != self.nodes.len() {
            return Err(GraphError::Cycle);
        }
        Ok(order)
    }

    /// Output node for a channel. If several target one channel, the lowest id wins so that
    /// evaluation, preview and export always agree.
    pub fn output_for(&self, channel: Channel) -> Option<&Node> {
        self.nodes.iter().filter(|n| n.channel() == Some(channel)).min_by_key(|n| n.id)
    }

    pub fn validate(&self) -> Result<(), GraphError> {
        if self.version != FORMAT_VERSION {
            return Err(GraphError::BadVersion(self.version));
        }
        if !(16..=8192).contains(&self.resolution) || !self.resolution.is_power_of_two() {
            return Err(GraphError::BadResolution(self.resolution));
        }
        for n in &self.nodes {
            if n.def().is_none() {
                return Err(GraphError::UnknownKind(n.kind.clone()));
            }
        }
        for e in &self.edges {
            let src = self.node(e.from).ok_or(GraphError::MissingNode(e.from))?;
            if src.def().unwrap().output.is_none() {
                return Err(GraphError::NoOutput(src.kind.clone()));
            }
            let dst = self.node(e.to).ok_or(GraphError::MissingNode(e.to))?;
            if !dst.def().unwrap().inputs.iter().any(|p| p.name == e.to_port) {
                return Err(GraphError::MissingPort(dst.kind.clone(), e.to_port.clone()));
            }
        }
        self.topo_order().map(|_| ())
    }

    /// Where an image input's path points: `~/` is home, a relative path is read from
    /// `base_dir` (else the working directory).
    pub fn resolve_path(&self, path: &str) -> std::path::PathBuf {
        use std::path::{Path, PathBuf};
        if let Some(rest) = path.strip_prefix("~/") {
            if let Some(home) = std::env::var_os("HOME") {
                return Path::new(&home).join(rest);
            }
        }
        let p = PathBuf::from(path);
        match (&self.base_dir, p.is_relative()) {
            (Some(dir), true) => dir.join(p),
            _ => p,
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("graph is always serializable")
    }

    pub fn from_json(s: &str) -> Result<Graph, GraphError> {
        let g: Graph = serde_json::from_str(s).map_err(|e| GraphError::Parse(e.to_string()))?;
        g.validate()?;
        Ok(g)
    }
}
