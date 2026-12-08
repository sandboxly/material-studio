//! Runs MCP tool calls on the UI thread, so each change shows on screen and is one undo step.
//! Protocol and graph editing live in `ms-mcp`; this file connects them to the controller.
use crate::bridge::qobject::Controller;
use crate::bridge::q;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use ms_export::export::material_path;
use ms_export::langsommar::would_overwrite;
use ms_export::{ExportRequest, LangsommarRequest};
use ms_graph::{Channel, NodeId};
use ms_mcp::image::{fit, tile2x2, Rgba};
use ms_mcp::link::Listener;
use ms_mcp::tools::{image, json_text, text, to_mcp, Args, Content, CHANNELS, ENVIRONMENTS, MESHES};
use ms_mcp::{ops, Step, ToolResult};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::Duration;

/// Longest the UI thread may take to pick up a call. Only a hung UI comes close.
const UI_TIMEOUT: Duration = Duration::from_secs(30);

fn wait<T>(rx: std::sync::mpsc::Receiver<Result<T, String>>, secs: u64, what: &str) -> Result<T, String> {
    rx.recv_timeout(Duration::from_secs(secs)).map_err(|_| format!("Timed out waiting for {what}."))?
}

fn unsaved_refusal() -> ToolResult {
    Err("The document has unsaved changes. Save it first, or pass discard_changes: true if the person \
         agreed to lose them."
        .into())
}

impl Controller {
    /// Listens for the MCP bridge. `MS_MCP=0` turns this off.
    pub(crate) fn start_mcp(mut self: Pin<&mut Self>) {
        if std::env::var("MS_MCP").is_ok_and(|v| v == "0") {
            return;
        }
        let thread = self.qt_thread();
        let handler: ms_mcp::link::Handler = Arc::new(move |tool: &str, args: Value| {
            let (tx, rx) = channel();
            let tool = tool.to_string();
            let queued = thread.queue(move |c: Pin<&mut Controller>| {
                let _ = tx.send(c.mcp_call(&tool, args));
            });
            if queued.is_err() {
                return to_mcp(Err("Material Studio is closing.".into()));
            }
            match rx.recv_timeout(UI_TIMEOUT) {
                Ok(step) => to_mcp(step.finish()),
                Err(_) => to_mcp(Err("Material Studio's window did not respond. A dialog may be open.".into())),
            }
        });
        match Listener::start(handler) {
            Ok(l) => self.as_mut().rust_mut().mcp = Some(l),
            Err(e) => eprintln!("MCP is unavailable: {e}"),
        }
    }

    fn mcp_call(self: Pin<&mut Self>, tool: &str, args: Value) -> Step {
        let r = match tool {
            "get_document" => self.mcp_document(&args),
            "list_node_types" => list_node_types(&args),
            "edit_graph" => self.mcp_edit(&args),
            "replace_graph" => self.mcp_replace(&args),
            "undo" => self.mcp_history(&args, true),
            "redo" => self.mcp_history(&args, false),
            "new_document" => self.mcp_new(&args),
            "open_document" => self.mcp_open(&args),
            "save_document" => self.mcp_save(&args),
            "set_preview" => self.mcp_set_preview(&args),
            "set_ui" => self.mcp_set_ui(&args),
            "get_image" => return self.mcp_image(&args),
            "capture_preview" => return self.mcp_capture(&args),
            "screenshot_app" => return self.mcp_screenshot(&args),
            "export_to_godot" => return self.mcp_export(&args),
            "export_for_langsommar" => return self.mcp_export_langsommar(&args),
            other => Err(format!("Unknown tool `{other}`.")),
        };
        Step::Done(r)
    }

    fn preview_json(&self) -> Value {
        json!({
            "state": self.preview_state().to_string(),
            "message": self.preview_message().to_string(),
            "renderer": "langsommar",
            "mesh": self.preview_mesh().to_string(),
            "environment": self.preview_environment().to_string(),
            "uv_scale": *self.preview_uv_scale(),
            "camera": {"yaw": self.yaw, "pitch": self.pitch, "distance": self.distance},
        })
    }

    fn mcp_document(&self, args: &Value) -> ToolResult {
        let a = Args::of(args)?;
        let mut v = json!({
            "name": self.document_name().to_string(),
            "path": self.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "unsaved_changes": *self.dirty(),
            "can_undo": *self.can_undo(),
            "can_redo": *self.can_redo(),
            "selected_node": self.viewed.map(|n| n.0),
            "status": self.status_text().to_string(),
            "error": self.error_text().to_string(),
            "preview": self.preview_json(),
            "export": {
                "project": self.export_project().to_string(),
                "subfolder": self.export_subfolder().to_string(),
                "langsommar_folder": self.langsommar_folder().to_string(),
                "last": self.last_export().to_string(),
            },
        });
        if a.bool("include_graph")?.unwrap_or(true) {
            v["graph"] = serde_json::to_value(&self.doc.graph).expect("graphs serialize");
        }
        json_text(&v)
    }

    fn mcp_edit(mut self: Pin<&mut Self>, args: &Value) -> ToolResult {
        let ops = args.get("ops").and_then(Value::as_array).ok_or("`ops` must be a list of operations.")?;
        let r = self.as_mut().rust_mut().doc.edit(|g| ops::edit_graph(g, ops))?;
        self.refresh(true);
        json_text(&r)
    }

    fn mcp_replace(mut self: Pin<&mut Self>, args: &Value) -> ToolResult {
        let g = ops::graph_from_value(&self.doc.graph, args.get("graph").unwrap_or(&Value::Null))?;
        let (nodes, edges) = (g.nodes.len(), g.edges.len());
        self.as_mut().rust_mut().doc.edit(|cur| {
            *cur = g;
            Ok::<_, ()>(())
        }).expect("cannot fail");
        self.as_mut().refresh(true);
        self.ui_requested(q(json!({"frame_all": true}).to_string()));
        text(format!("Replaced the graph: {nodes} nodes, {edges} connections. Undo restores the previous one."))
    }

    fn mcp_history(mut self: Pin<&mut Self>, args: &Value, undo: bool) -> ToolResult {
        let steps = Args::of(args)?.i64("steps")?.unwrap_or(1).clamp(1, 200);
        let mut done = 0;
        for _ in 0..steps {
            let mut r = self.as_mut().rust_mut();
            if !(if undo { r.doc.undo() } else { r.doc.redo() }) {
                break;
            }
            done += 1;
        }
        if done > 0 {
            self.as_mut().refresh(true);
        }
        let what = if undo { "Undid" } else { "Redid" };
        text(format!("{what} {done} of {steps} steps. can_undo: {}, can_redo: {}.", self.doc.can_undo(), self.doc.can_redo()))
    }

    fn mcp_new(mut self: Pin<&mut Self>, args: &Value) -> ToolResult {
        if *self.dirty() && !Args::of(args)?.bool("discard_changes")?.unwrap_or(false) {
            return unsaved_refusal();
        }
        self.as_mut().load_document(ms_backend::sample::starter_graph(), None);
        self.ui_requested(q(json!({"frame_all": true, "select": -1}).to_string()));
        text("Started a new document from the starter graph.")
    }

    fn mcp_open(mut self: Pin<&mut Self>, args: &Value) -> ToolResult {
        let a = Args::of(args)?;
        let path = PathBuf::from(a.str("path")?.ok_or("`path` is missing.")?);
        if *self.dirty() && !a.bool("discard_changes")?.unwrap_or(false) {
            return unsaved_refusal();
        }
        self.as_mut().open_path(path.clone())?;
        self.as_mut().ui_requested(q(json!({"frame_all": true, "select": -1}).to_string()));
        let g = &self.doc.graph;
        text(format!("Opened {}: {} nodes at {} px.", path.display(), g.nodes.len(), g.resolution))
    }

    fn mcp_save(self: Pin<&mut Self>, args: &Value) -> ToolResult {
        let path = match Args::of(args)?.str("path")? {
            Some(p) => {
                let mut p = PathBuf::from(p);
                if p.extension().is_none() {
                    p.set_extension("msgraph");
                }
                p
            }
            None => self.path.clone().ok_or("This document has never been saved, so give a `path`.")?,
        };
        self.write_to(path.clone())?;
        text(format!("Saved {}.", path.display()))
    }

    fn mcp_set_preview(mut self: Pin<&mut Self>, args: &Value) -> ToolResult {
        let a = Args::of(args)?;
        // Check everything before changing anything.
        let mesh = a.choice("mesh", &MESHES)?;
        let env = a.choice("environment", &ENVIRONMENTS)?;
        let uv = a.f32("uv_scale")?;
        if uv.is_some_and(|u| !(u > 0.0 && u <= 64.0)) {
            return Err("`uv_scale` must be above 0 and at most 64.".into());
        }
        let (yaw, pitch, distance) = (a.f32("yaw")?, a.f32("pitch")?, a.f32("distance")?);
        let restart = a.bool("restart")?.unwrap_or(false);

        if let Some(m) = mesh {
            self.as_mut().set_mesh(&q(m));
        }
        if let Some(e) = env {
            self.as_mut().set_environment(&q(e));
        }
        if let Some(u) = uv {
            self.as_mut().set_uv_scale(u);
        }
        if yaw.is_some() || pitch.is_some() || distance.is_some() {
            let mut r = self.as_mut().rust_mut();
            if let Some(y) = yaw {
                r.yaw = y;
            }
            if let Some(p) = pitch {
                r.pitch = p.clamp(-1.5, 1.5);
            }
            if let Some(d) = distance {
                r.distance = d.clamp(0.8, 12.0);
            }
            self.as_mut().send_camera();
        }
        if restart {
            self.as_mut().restart_preview();
        }
        json_text(&self.preview_json())
    }

    fn mcp_set_ui(mut self: Pin<&mut Self>, args: &Value) -> ToolResult {
        let a = Args::of(args)?;
        let mut req = json!({});
        if let Some(id) = a.i64("select_node")? {
            if id >= 0 && self.doc.graph.node(NodeId(id as u64)).is_none() {
                return Err(format!("Node {id} does not exist."));
            }
            req["select"] = json!(id.max(-1));
        }
        if let Some(p) = a.choice("panel", &["3d", "2d"])? {
            req["panel"] = json!(p);
        }
        if let Some(t) = a.bool("show_tiled")? {
            req["tiled"] = json!(t);
        }
        if a.bool("frame_all")? == Some(true) {
            req["frame_all"] = json!(true);
        }
        self.as_mut().ui_requested(q(req.to_string()));
        text("Done.")
    }

    fn mcp_image(&self, args: &Value) -> Step {
        let r = (|| {
            let a = Args::of(args)?;
            let size = a.i64("size")?.unwrap_or(512).clamp(16, 2048) as u32;
            let tiled = a.bool("tiled")?.unwrap_or(false);
            let g = &self.doc.graph;
            let (node, label) = match (a.i64("node")?, a.choice("channel", &CHANNELS)?) {
                (Some(id), None) => {
                    let n = g.node(NodeId(id as u64)).ok_or(format!("Node {id} does not exist."))?;
                    (n.id, format!("Node {id} ({})", n.kind))
                }
                (None, Some(c)) => {
                    let ch = Channel::ALL.into_iter().find(|x| x.id() == c).expect("listed");
                    let out = g.output_for(ch).ok_or(format!("No material output writes {c}."))?;
                    if g.input_of(out.id, "input").is_none() {
                        return Err(format!("Nothing is connected to the {c} output (node {}).", out.id.0));
                    }
                    (out.id, format!("The {c} map (output node {})", out.id.0))
                }
                _ => return Err("Give either `node` or `channel`.".into()),
            };
            let b = self.backend.as_ref().ok_or("The app is still starting.")?;
            Ok((b.read_image(self.graph_for_engine(), node, size), label, tiled))
        })();
        match r {
            Err(e) => Step::Done(Err(e)),
            Ok((rx, label, tiled)) => Step::Wait(Box::new(move || {
                let img = wait(rx, 120, "the image")?;
                let mut img = Rgba { width: img.width, height: img.height, data: img.rgba };
                let caption = format!("{label}, {}x{} px{}", img.width, img.height, if tiled { ", tiled 2x2" } else { "" });
                if tiled {
                    img = tile2x2(&img);
                }
                image(caption, &img)
            })),
        }
    }

    fn mcp_capture(&self, args: &Value) -> Step {
        let max = match Args::of(args).and_then(|a| a.i64("max_size")) {
            Ok(m) => m.unwrap_or(1024).clamp(64, 4096) as u32,
            Err(e) => return Step::Done(Err(e)),
        };
        let Some(b) = &self.backend else { return Step::Done(Err("The app is still starting.".into())) };
        let rx = b.capture_preview();
        let info = self.preview_json();
        Step::Wait(Box::new(move || {
            let f = wait(rx, 90, "the 3D preview")?;
            let img = fit(Rgba { width: f.width, height: f.height, data: f.rgba }, max);
            image(
                format!(
                    "{} on a {} in the {} environment. {}",
                    info["renderer"].as_str().unwrap_or_default(),
                    info["mesh"].as_str().unwrap_or_default(),
                    info["environment"].as_str().unwrap_or_default(),
                    info["message"].as_str().unwrap_or_default(),
                ),
                &img,
            )
        }))
    }

    fn mcp_screenshot(&self, args: &Value) -> Step {
        let max = match Args::of(args).and_then(|a| a.i64("max_size")) {
            Ok(m) => m.unwrap_or(1600).clamp(64, 4096) as i32,
            Err(e) => return Step::Done(Err(e)),
        };
        let Some(b) = &self.backend else { return Step::Done(Err("The app is still starting.".into())) };
        // Show the result of the latest edit, not empty thumbnails or the previous material. A
        // preview capture also waits for evaluation, and its frame reaches the window first.
        let preview = (self.preview_state().to_string() == "running").then(|| b.capture_preview());
        let settled = b.settled();
        let thread = self.qt_thread();
        Step::Wait(Box::new(move || {
            if let Some(rx) = preview {
                let _ = rx.recv_timeout(Duration::from_secs(90)); // A stopped preview is still worth a picture.
            }
            wait(settled, 120, "the graph to finish updating")?;
            let (tx, rx) = channel();
            // Queued behind the image updates, so the window has them when it draws.
            thread
                .queue(move |_: Pin<&mut Controller>| {
                    let _ = tx.send(crate::bridge::qobject::ms_grab_window(max));
                })
                .map_err(|_| "Material Studio is closing.")?;
            let png = rx.recv_timeout(UI_TIMEOUT).map_err(|_| "Timed out waiting for the window picture.")?;
            if png.is_empty() {
                return Err("The window could not be captured.".into());
            }
            Ok(vec![Content::Text("The Material Studio window.".into()), Content::Png(png)])
        }))
    }

    fn mcp_export(mut self: Pin<&mut Self>, args: &Value) -> Step {
        let r = (|| {
            let a = Args::of(args)?;
            let name = a.str("name")?.ok_or("`name` is missing.")?.to_string();
            if let Some(p) = a.str("project")? {
                let p = PathBuf::from(p);
                if !p.join("project.godot").is_file() {
                    return Err(format!("{} is not a Godot project: it has no project.godot.", p.display()));
                }
                self.as_mut().set_export_project(q(p.to_string_lossy()));
                self.as_mut().rust_mut().settings.export_project = Some(p);
                self.as_mut().persist();
            }
            let project = self.export_project().to_string();
            if project.is_empty() {
                return Err("No Godot project has been chosen yet, so give `project`.".into());
            }
            let subfolder = match a.str("subfolder")? {
                Some(s) => s.to_string(),
                None => self.export_subfolder().to_string(),
            };
            let project = PathBuf::from(project);
            let req = ExportRequest { project: &project, subfolder: &subfolder, name: &name };
            if material_path(&req).exists() && !a.bool("overwrite")?.unwrap_or(false) {
                return Err(format!("{} already exists. Pass overwrite: true to replace it.", material_path(&req).display()));
            }
            self.as_mut().rust_mut().settings.export_subfolder = Some(subfolder.clone());
            self.as_mut().set_export_subfolder(q(&subfolder));
            self.as_mut().set_last_export(QString::default());
            self.as_mut().persist();
            let job = ms_backend::ExportJob {
                graph: self.graph_for_engine(),
                name,
                target: ms_backend::ExportTarget::Godot { project, subfolder },
            };
            let b = self.backend.as_ref().ok_or("The app is still starting.")?;
            Ok(b.export_with_reply(job))
        })();
        match r {
            Err(e) => Step::Done(Err(e)),
            Ok(rx) => Step::Wait(Box::new(move || match wait(rx, 600, "the export")? {
                ms_backend::ExportReport::Godot(report) => json_text(&json!({
                    "material": report.res_path,
                    "file": report.material.to_string_lossy(),
                    "textures": report.textures.iter().map(|t| t.to_string_lossy()).collect::<Vec<_>>(),
                })),
                ms_backend::ExportReport::Langsommar(_) => Err("unexpected export kind".into()),
            })),
        }
    }

    fn mcp_export_langsommar(mut self: Pin<&mut Self>, args: &Value) -> Step {
        let r = (|| {
            let a = Args::of(args)?;
            let name = a.str("name")?.ok_or("`name` is missing.")?.to_string();
            if let Some(f) = a.str("folder")? {
                let f = std::path::absolute(f).map_err(|e| e.to_string())?;
                self.as_mut().set_langsommar_folder(q(f.to_string_lossy()));
                self.as_mut().rust_mut().settings.langsommar_folder = Some(f);
                self.as_mut().persist();
            }
            let folder = self.langsommar_folder().to_string();
            if folder.is_empty() {
                return Err("No folder has been chosen yet, so give `folder`.".into());
            }
            let folder = PathBuf::from(folder);
            if would_overwrite(&LangsommarRequest { folder: &folder, name: &name }) && !a.bool("overwrite")?.unwrap_or(false) {
                return Err(format!("{}/{name}_*.png already exist. Pass overwrite: true to replace them.", folder.display()));
            }
            self.as_mut().set_last_export(QString::default());
            let job = ms_backend::ExportJob { graph: self.graph_for_engine(), name, target: ms_backend::ExportTarget::Langsommar { folder } };
            let b = self.backend.as_ref().ok_or("The app is still starting.")?;
            Ok(b.export_with_reply(job))
        })();
        match r {
            Err(e) => Step::Done(Err(e)),
            Ok(rx) => Step::Wait(Box::new(move || match wait(rx, 600, "the export")? {
                ms_backend::ExportReport::Langsommar(report) => json_text(&json!({
                    "textures": report.textures.iter().map(|t| t.to_string_lossy()).collect::<Vec<_>>(),
                    "not_written": report.skipped.iter().map(|c| c.id()).collect::<Vec<_>>(),
                    "stale": report.stale.iter().map(|t| t.to_string_lossy()).collect::<Vec<_>>(),
                })),
                ms_backend::ExportReport::Godot(_) => Err("unexpected export kind".into()),
            })),
        }
    }
}

fn list_node_types(args: &Value) -> ToolResult {
    let a = Args::of(args)?;
    let kinds = match args.get("kinds") {
        Some(Value::Array(k)) => Some(k.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
        Some(Value::Null) | None => None,
        Some(_) => return Err("`kinds` must be a list of strings.".into()),
    };
    json_text(&ops::node_types(a.str("category")?, kinds))
}
