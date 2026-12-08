//! The tools Material Studio offers, their input schemas, and the result format.
use crate::image::{base64, encode_png, Rgba};
use serde_json::{json, Map, Value};

pub enum Content {
    Text(String),
    Png(Vec<u8>),
}

/// Content for the agent, or a message saying what went wrong and how to fix it.
pub type ToolResult = Result<Vec<Content>, String>;

/// What the app's UI thread returns for a tool call: the result, or work that waits for a
/// worker thread. Waiting happens on the connection's thread so the UI never blocks.
pub enum Step {
    Done(ToolResult),
    Wait(Box<dyn FnOnce() -> ToolResult + Send>),
}

impl Step {
    pub fn finish(self) -> ToolResult {
        match self {
            Step::Done(r) => r,
            Step::Wait(f) => f(),
        }
    }
}

pub fn text(s: impl Into<String>) -> ToolResult {
    Ok(vec![Content::Text(s.into())])
}

pub fn json_text(v: &Value) -> ToolResult {
    text(serde_json::to_string_pretty(v).expect("JSON values serialize"))
}

/// A caption and an image.
pub fn image(caption: impl Into<String>, img: &Rgba) -> ToolResult {
    Ok(vec![Content::Text(caption.into()), Content::Png(encode_png(img)?)])
}

/// An MCP `CallToolResult`.
pub fn to_mcp(r: ToolResult) -> Value {
    match r {
        Ok(content) => {
            let items: Vec<Value> = content
                .iter()
                .map(|c| match c {
                    Content::Text(t) => json!({"type": "text", "text": t}),
                    Content::Png(b) => json!({"type": "image", "mimeType": "image/png", "data": base64(b)}),
                })
                .collect();
            json!({"content": items})
        }
        Err(msg) => json!({"content": [{"type": "text", "text": msg}], "isError": true}),
    }
}

/// Sent with `initialize`; agents read it before choosing tools.
pub const INSTRUCTIONS: &str = "\
Material Studio is a node-based editor for procedural, tileable PBR materials with a live 3D \
preview drawn by Langsommar's own renderer (the game's shaders, sun, sky, fog and grade), so a \
material looks there as it will in the game. The person watches the app while you work: every change shows on screen and is one \
undo step they can revert.

A good loop: get_document to see what is open; list_node_types once to learn the nodes; \
edit_graph to build or change the graph (string refs name new nodes within one call; finish \
large additions with an auto_layout operation); get_image on a node or a material channel to \
check a result (tiled: true shows seams); capture_preview to see the material lit as in the game; \
save_document, export_for_langsommar (the game's map set) or export_to_godot when the person \
wants it kept.

Material output nodes (kind `output`) choose their PBR map with the `channel` parameter. \
Subsurface is a colour map of light passing through the material: its hue is the colour the \
light takes, its brightness how much gets through (white-ish = thin and translucent like a wax \
rim or a leaf, black = opaque); leave it unconnected for none, and judge it with the backlit \
preview environment. All \
generators tile seamlessly, so keep integer scales and frequencies. Never discard unsaved \
changes (new_document and open_document refuse to) unless the person has agreed. Paths may be \
relative to the current working directory.";

fn tool(name: &str, title: &str, description: &str, props: Value, required: &[&str], read_only: bool) -> Value {
    let mut schema = json!({"type": "object", "properties": props, "additionalProperties": false});
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": schema,
        "annotations": {"readOnlyHint": read_only, "destructiveHint": false, "openWorldHint": false},
    })
}

const NODE_REF: &str = "Node id (integer), or the string ref of a node added earlier in this call.";

pub const CHANNELS: [&str; ms_graph::Channel::ALL.len()] = ms_graph::Channel::IDS;
pub use ms_preview::{ENVIRONMENTS, MESHES};

pub fn list() -> Vec<Value> {
    let node_ref = json!({"type": ["integer", "string"], "description": NODE_REF});
    vec![
        tool(
            "get_document",
            "Get document",
            "The open document: its file, whether it has unsaved changes, undo state, the selected node, \
             preview settings, the status and error lines the person sees, and the node graph. Node \
             params list only values that differ from the defaults given by list_node_types.",
            json!({"include_graph": {"type": "boolean", "default": true}}),
            &[],
            true,
        ),
        tool(
            "list_node_types",
            "List node types",
            "Node types with their inputs, output kind (gray or color, none for material outputs) and \
             parameters (type, range, default, enum options). Gray inputs accept color outputs \
             through luminance. Unconnected inputs use a constant.",
            json!({
                "category": {"type": "string", "description": "Only this category, e.g. Generators."},
                "kinds": {"type": "array", "items": {"type": "string"}, "description": "Only these kinds."},
            }),
            &[],
            true,
        ),
        tool(
            "edit_graph",
            "Edit graph",
            "Applies operations in order, as one undo step. If any operation fails, nothing changes and \
             the error names the operation. Operations:\n\
             {op:\"add\", kind, ref?, pos?:[x,y], params?} adds a node; ref is a name for later operations. \
             Without pos it goes next to the nodes it connects to.\n\
             {op:\"set\", node, params:{name: value}} sets parameters; null restores the default. Values: \
             numbers, booleans, colors as [r,g,b(,a)] in 0..1 or \"#rrggbb\", enums as option name or \
             index, gradients as [{pos, color}] with at most 8 stops, text (an image input's path) as a \
             string: relative to the open graph file's folder, or ~/ or absolute.\n\
             {op:\"connect\", from, to, port?} wires from's output into an input of to, replacing any \
             wire already there; port may be left out when to has one input.\n\
             {op:\"disconnect\", to, port?}\n\
             {op:\"remove\", node}\n\
             {op:\"move\", node, pos:[x,y]}\n\
             {op:\"resolution\", size} sets the texture size (256 to 4096 are offered in the UI).\n\
             {op:\"rename\", name}\n\
             {op:\"auto_layout\"} arranges all nodes in columns from inputs to outputs.\n\
             Returns the ids of added nodes by ref.",
            json!({
                "ops": {"type": "array", "minItems": 1, "items": {
                    "type": "object",
                    "properties": {
                        "op": {"type": "string", "enum": ["add", "set", "connect", "disconnect", "remove", "move", "resolution", "rename", "auto_layout"]},
                        "kind": {"type": "string"},
                        "ref": {"type": "string"},
                        "node": node_ref.clone(),
                        "from": node_ref.clone(),
                        "to": node_ref,
                        "port": {"type": "string"},
                        "pos": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                        "params": {"type": "object"},
                        "size": {"type": "integer"},
                        "name": {"type": "string"},
                    },
                    "required": ["op"],
                }},
            }),
            &["ops"],
            false,
        ),
        tool(
            "replace_graph",
            "Replace graph",
            "Replaces the whole graph, as one undo step, then frames it on the canvas. Takes the format \
             of get_document's graph and of .msgraph files; name, resolution and next_id may be left out.",
            json!({"graph": {"type": "object"}}),
            &["graph"],
            false,
        ),
        tool("undo", "Undo", "Undoes edits, the person's or yours.", json!({"steps": {"type": "integer", "minimum": 1, "default": 1}}), &[], false),
        tool("redo", "Redo", "Redoes undone edits.", json!({"steps": {"type": "integer", "minimum": 1, "default": 1}}), &[], false),
        tool(
            "new_document",
            "New document",
            "Starts a new document from the starter graph. Refuses if there are unsaved changes, unless \
             discard_changes is true, which the person must have agreed to.",
            json!({"discard_changes": {"type": "boolean", "default": false}}),
            &[],
            false,
        ),
        tool(
            "open_document",
            "Open document",
            "Opens a .msgraph file. Refuses if there are unsaved changes, unless discard_changes is \
             true, which the person must have agreed to.",
            json!({"path": {"type": "string"}, "discard_changes": {"type": "boolean", "default": false}}),
            &["path"],
            false,
        ),
        tool(
            "save_document",
            "Save document",
            "Saves to path, or to the document's current file when path is left out. Adds the .msgraph \
             extension if missing. Overwrites an existing file.",
            json!({"path": {"type": "string"}}),
            &[],
            false,
        ),
        tool(
            "get_image",
            "Get image",
            "Renders a node's output, or the map a material channel receives, as a PNG at most size \
             pixels square. tiled shows 2x2 copies, which reveals seams.",
            json!({
                "node": {"type": "integer"},
                "channel": {"type": "string", "enum": CHANNELS},
                "size": {"type": "integer", "minimum": 16, "maximum": 2048, "default": 512},
                "tiled": {"type": "boolean", "default": false},
            }),
            &[],
            true,
        ),
        tool(
            "set_preview",
            "Set preview",
            "Changes the 3D preview (Langsommar's renderer): mesh, lighting environment, texture \
             repeats (uv_scale) and camera (yaw in radians, pitch from -1.5 to 1.5, distance from 0.8 \
             to 12). Environments: studio (the game's afternoon, the key light from the upper left of \
             the view), outdoor (the island's afternoon sun), sunset, backlit (the sun behind the mesh \
             as the camera orbits: judge Subsurface with it) and neutral (the day's fill alone). \
             restart remakes the renderer. Returns the preview's settings and status.",
            json!({
                "mesh": {"type": "string", "enum": MESHES},
                "environment": {"type": "string", "enum": ENVIRONMENTS},
                "uv_scale": {"type": "number", "exclusiveMinimum": 0, "maximum": 64},
                "yaw": {"type": "number"},
                "pitch": {"type": "number"},
                "distance": {"type": "number"},
                "restart": {"type": "boolean"},
            }),
            &[],
            false,
        ),
        tool(
            "capture_preview",
            "Capture preview",
            "Waits until the 3D preview (Langsommar's renderer, as the game shades a prop) has drawn \
             the current material and settings and its antialiasing has settled, then returns it as a \
             PNG with the renderer's status line.",
            json!({"max_size": {"type": "integer", "minimum": 64, "maximum": 4096, "default": 1024}}),
            &[],
            true,
        ),
        tool(
            "screenshot_app",
            "Screenshot app",
            "A picture of the whole Material Studio window as the person sees it.",
            json!({"max_size": {"type": "integer", "minimum": 64, "maximum": 4096, "default": 1600}}),
            &[],
            true,
        ),
        tool(
            "set_ui",
            "Set UI",
            "Changes what the person sees. select_node selects a node, showing its parameters and its \
             output in the 2D view (-1 clears the selection). panel switches the preview panel between \
             3d and 2d. show_tiled tiles the 2D view. frame_all fits all nodes in the canvas.",
            json!({
                "select_node": {"type": "integer"},
                "panel": {"type": "string", "enum": ["3d", "2d"]},
                "show_tiled": {"type": "boolean"},
                "frame_all": {"type": "boolean"},
            }),
            &[],
            false,
        ),
        tool(
            "export_to_godot",
            "Export to Godot",
            "Bakes every connected map and writes a StandardMaterial3D .tres with PNG textures into a \
             Godot project, then reports what it wrote. project is the folder holding project.godot; \
             without it the project chosen last is used, and a given one is remembered. Refuses to \
             replace an existing material unless overwrite is true.",
            json!({
                "name": {"type": "string", "description": "Letters, digits, _ and -."},
                "project": {"type": "string"},
                "subfolder": {"type": "string", "description": "Folder inside the project. Defaults to the last one used."},
                "overwrite": {"type": "boolean", "default": false},
            }),
            &["name"],
            false,
        ),
        tool(
            "export_for_langsommar",
            "Export for Langsommar",
            "Bakes the maps the game wears on a prop and writes them as Langsommar's map set, \
             <folder>/<name>_<map>.png for albedo, normal, roughness, metallic, ao and subsurface \
             (the names the game's msset.rs reads; no .tres). folder is any folder, e.g. \
             <langsommar>/game/assets/<thing>/materials; without it the folder used last is used, and \
             a given one is remembered. Reports the files, the connected channels not written \
             (height, emission, opacity: the game does not read them) and stale files of the set \
             whose channel is no longer connected. Refuses to replace existing files unless \
             overwrite is true.",
            json!({
                "name": {"type": "string", "description": "The set's name. Letters, digits, _ and -."},
                "folder": {"type": "string"},
                "overwrite": {"type": "boolean", "default": false},
            }),
            &["name"],
            false,
        ),
    ]
}

/// Typed access to tool arguments, with messages that say what was expected.
pub struct Args<'a>(pub &'a Map<String, Value>);

impl<'a> Args<'a> {
    pub fn of(v: &'a Value) -> Result<Args<'a>, String> {
        static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
        match v {
            Value::Object(m) => Ok(Args(m)),
            Value::Null => Ok(Args(EMPTY.get_or_init(Map::new))),
            _ => Err("Arguments must be an object.".into()),
        }
    }
    fn get(&self, k: &str) -> Option<&'a Value> {
        self.0.get(k).filter(|v| !v.is_null())
    }
    pub fn bool(&self, k: &str) -> Result<Option<bool>, String> {
        self.get(k).map(|v| v.as_bool().ok_or(format!("`{k}` must be true or false."))).transpose()
    }
    pub fn str(&self, k: &str) -> Result<Option<&'a str>, String> {
        self.get(k).map(|v| v.as_str().ok_or(format!("`{k}` must be a string."))).transpose()
    }
    pub fn f32(&self, k: &str) -> Result<Option<f32>, String> {
        self.get(k)
            .map(|v| v.as_f64().filter(|f| f.is_finite()).map(|f| f as f32).ok_or(format!("`{k}` must be a number.")))
            .transpose()
    }
    pub fn i64(&self, k: &str) -> Result<Option<i64>, String> {
        self.get(k)
            .map(|v| {
                v.as_i64()
                    .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
                    .ok_or(format!("`{k}` must be a whole number."))
            })
            .transpose()
    }
    /// A string from a fixed set.
    pub fn choice(&self, k: &str, options: &[&str]) -> Result<Option<&'a str>, String> {
        match self.str(k)? {
            Some(s) if !options.contains(&s) => Err(format!("`{k}` must be one of {}.", options.join(", "))),
            other => Ok(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_have_unique_names_and_object_schemas() {
        let tools = list();
        let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), tools.len());
        for t in &tools {
            assert_eq!(t["inputSchema"]["type"], "object");
            for r in t["inputSchema"]["required"].as_array().into_iter().flatten() {
                assert!(t["inputSchema"]["properties"].get(r.as_str().unwrap()).is_some(), "{t}");
            }
        }
    }

    #[test]
    fn errors_become_error_results() {
        let v = to_mcp(Err("nope".into()));
        assert_eq!(v["isError"], true);
        assert_eq!(v["content"][0]["text"], "nope");
        let v = to_mcp(Ok(vec![Content::Png(vec![1, 2, 3])]));
        assert_eq!(v["content"][0]["data"], "AQID");
        assert!(v.get("isError").is_none());
    }

    #[test]
    fn args_report_type_errors() {
        let v = json!({"a": "x", "n": 2.0, "f": 1.5});
        let a = Args::of(&v).unwrap();
        assert_eq!(a.i64("n").unwrap(), Some(2));
        assert!(a.i64("f").is_err());
        assert!(a.bool("a").is_err());
        assert_eq!(a.str("missing").unwrap(), None);
        assert!(a.choice("a", &["y", "z"]).unwrap_err().contains("y, z"));
        assert!(Args::of(&Value::Null).unwrap().bool("x").unwrap().is_none());
    }
}
