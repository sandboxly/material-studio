//! The QML-facing controller. It owns the document and forwards work to `ms-backend`; all
//! real logic lives in the Qt-free crates, where it can be tested without a GUI.
#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
        include!("ms_image_store.h");
        fn ms_install_image_provider(engine: Pin<&mut QQmlApplicationEngine>);
        fn ms_set_image(key: &str, width: u32, height: u32, rgba: &[u8]);
        fn ms_clear_images();
        fn ms_send_mouse(kind: i32, x: f64, y: f64, button: i32);
        fn ms_send_key(key: i32);
        fn ms_grab_window(max_size: i32) -> Vec<u8>;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, graph_json, cxx_name = "graphJson")]
        #[qproperty(QString, catalogue_json, cxx_name = "catalogueJson")]
        #[qproperty(bool, can_undo, cxx_name = "canUndo")]
        #[qproperty(bool, can_redo, cxx_name = "canRedo")]
        #[qproperty(bool, dirty)]
        #[qproperty(QString, document_name, cxx_name = "documentName")]
        #[qproperty(i32, resolution)]
        #[qproperty(i32, thumb_rev, cxx_name = "thumbRev")]
        #[qproperty(i32, view_rev, cxx_name = "viewRev")]
        #[qproperty(i32, preview_rev, cxx_name = "previewRev")]
        #[qproperty(QString, preview_state, cxx_name = "previewState")]
        #[qproperty(QString, preview_message, cxx_name = "previewMessage")]
        #[qproperty(QString, status_text, cxx_name = "statusText")]
        #[qproperty(QString, error_text, cxx_name = "errorText")]
        #[qproperty(QString, export_project, cxx_name = "exportProject")]
        #[qproperty(QString, export_subfolder, cxx_name = "exportSubfolder")]
        #[qproperty(QString, langsommar_folder, cxx_name = "langsommarFolder")]
        #[qproperty(QString, last_export, cxx_name = "lastExport")]
        #[qproperty(QString, screenshot_path, cxx_name = "screenshotPath")]
        #[qproperty(QString, preview_mesh, cxx_name = "previewMesh")]
        #[qproperty(QString, preview_environment, cxx_name = "previewEnvironment")]
        #[qproperty(f32, preview_uv_scale, cxx_name = "previewUvScale")]
        type Controller = super::ControllerRust;

        /// Asks the window to change what it shows: JSON with `select`, `panel`, `tiled`, `frame_all`.
        #[qsignal] #[cxx_name = "uiRequested"]
        fn ui_requested(self: Pin<&mut Controller>, request: QString);

        #[qinvokable] fn start(self: Pin<&mut Controller>);
        #[qinvokable] #[cxx_name = "addNode"]
        fn add_node(self: Pin<&mut Controller>, kind: &QString, x: f32, y: f32) -> i32;
        #[qinvokable] #[cxx_name = "duplicateNode"]
        fn duplicate_node(self: Pin<&mut Controller>, id: i32) -> i32;
        #[qinvokable] #[cxx_name = "removeNode"]
        fn remove_node(self: Pin<&mut Controller>, id: i32);
        #[qinvokable] #[cxx_name = "moveNode"]
        fn move_node(self: Pin<&mut Controller>, id: i32, x: f32, y: f32);
        #[qinvokable] #[cxx_name = "connectPorts"]
        fn connect_ports(self: Pin<&mut Controller>, from: i32, to: i32, port: &QString);
        #[qinvokable] #[cxx_name = "disconnectPort"]
        fn disconnect_port(self: Pin<&mut Controller>, to: i32, port: &QString);
        #[qinvokable] #[cxx_name = "moveEdge"]
        fn move_edge(self: Pin<&mut Controller>, from: i32, old_to: i32, old_port: &QString, new_to: i32, new_port: &QString);
        #[qinvokable] #[cxx_name = "setParam"]
        fn set_param(self: Pin<&mut Controller>, id: i32, name: &QString, json: &QString);
        #[qinvokable] #[cxx_name = "endEdit"]
        fn end_edit(self: Pin<&mut Controller>);
        #[qinvokable] #[cxx_name = "setViewedNode"]
        fn set_viewed_node(self: Pin<&mut Controller>, id: i32);
        #[qinvokable] fn undo(self: Pin<&mut Controller>);
        #[qinvokable] fn redo(self: Pin<&mut Controller>);
        #[qinvokable] #[cxx_name = "newDocument"]
        fn new_document(self: Pin<&mut Controller>);
        #[qinvokable] #[cxx_name = "openFile"]
        fn open_file(self: Pin<&mut Controller>, url: &QUrl);
        /// Saves to the current path. Returns false if the document has none yet.
        #[qinvokable] fn save(self: Pin<&mut Controller>) -> bool;
        #[qinvokable] #[cxx_name = "saveAs"]
        fn save_as(self: Pin<&mut Controller>, url: &QUrl) -> bool;
        #[qinvokable] #[cxx_name = "changeResolution"]
        fn set_graph_resolution(self: Pin<&mut Controller>, size: i32);
        #[qinvokable] #[cxx_name = "setMesh"]
        fn set_mesh(self: Pin<&mut Controller>, name: &QString);
        #[qinvokable] #[cxx_name = "setEnvironment"]
        fn set_environment(self: Pin<&mut Controller>, name: &QString);
        #[qinvokable] fn orbit(self: Pin<&mut Controller>, dx: f32, dy: f32);
        #[qinvokable] fn dolly(self: Pin<&mut Controller>, amount: f32);
        #[qinvokable] #[cxx_name = "setUvScale"]
        fn set_uv_scale(self: Pin<&mut Controller>, scale: f32);
        #[qinvokable] #[cxx_name = "setPreviewSize"]
        fn set_preview_size(self: Pin<&mut Controller>, w: i32, h: i32);
        #[qinvokable] #[cxx_name = "restartPreview"]
        fn restart_preview(self: Pin<&mut Controller>);
        #[qinvokable] #[cxx_name = "chooseExportProject"]
        fn set_export_project_url(self: Pin<&mut Controller>, url: &QUrl);
        #[qinvokable] #[cxx_name = "exportWouldOverwrite"]
        fn export_would_overwrite(self: &Controller, subfolder: &QString, name: &QString) -> bool;
        #[qinvokable] #[cxx_name = "exportMaterial"]
        fn export_material(self: Pin<&mut Controller>, subfolder: &QString, name: &QString);
        #[qinvokable] #[cxx_name = "chooseLangsommarFolder"]
        fn set_langsommar_folder_url(self: Pin<&mut Controller>, url: &QUrl);
        #[qinvokable] #[cxx_name = "langsommarWouldOverwrite"]
        fn langsommar_would_overwrite(self: &Controller, name: &QString) -> bool;
        /// Langsommar's map set (`<name>_<map>.png`) into the chosen folder.
        #[qinvokable] #[cxx_name = "exportLangsommar"]
        fn export_langsommar(self: Pin<&mut Controller>, name: &QString);
    }

    extern "RustQt" {
        /// The graph as Rust holds it, for the UI test to check against.
        #[qinvokable] #[cxx_name = "currentGraphJson"]
        fn current_graph_json(self: &Controller) -> QString;
        /// 0 move, 1 press, 2 release. Button is a Qt::MouseButton value.
        #[qinvokable] #[cxx_name = "testMouse"]
        fn test_mouse(self: &Controller, kind: i32, x: f64, y: f64, button: i32);
        #[qinvokable] #[cxx_name = "testKey"]
        fn test_key(self: &Controller, key: i32);
        #[qinvokable] #[cxx_name = "testEnv"]
        fn test_env(self: &Controller, name: &QString) -> QString;
    }

    impl cxx_qt::Threading for Controller {}
}

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QUrl};
use ms_backend::worker::PreviewStatus;
use ms_backend::{catalogue, sample, Backend, ExportJob, ExportTarget, Settings, UiEvent};
use ms_export::export::material_path;
use ms_export::langsommar::would_overwrite;
use ms_export::{ExportRequest, LangsommarRequest};
use ms_graph::{Document, Graph, NodeId, ParamValue};
use std::path::PathBuf;
use std::sync::Arc;

pub struct ControllerRust {
    graph_json: QString,
    catalogue_json: QString,
    can_undo: bool,
    can_redo: bool,
    dirty: bool,
    document_name: QString,
    resolution: i32,
    thumb_rev: i32,
    view_rev: i32,
    preview_rev: i32,
    preview_state: QString,
    preview_message: QString,
    status_text: QString,
    error_text: QString,
    export_project: QString,
    export_subfolder: QString,
    langsommar_folder: QString,
    last_export: QString,
    screenshot_path: QString,
    preview_mesh: QString,
    preview_environment: QString,
    preview_uv_scale: f32,

    pub(crate) doc: Document,
    pub(crate) saved: Graph,
    pub(crate) path: Option<PathBuf>,
    pub(crate) backend: Option<Backend>,
    pub(crate) viewed: Option<NodeId>,
    pub(crate) settings: Settings,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    pub(crate) distance: f32,
    /// Lets Claude Code and other MCP clients drive the app (see `mcp.rs`).
    pub(crate) mcp: Option<ms_mcp::link::Listener>,
}

impl Default for ControllerRust {
    fn default() -> Self {
        let graph = sample::starter_graph();
        ControllerRust {
            graph_json: QString::default(),
            catalogue_json: QString::from(catalogue::catalogue_json().as_str()),
            can_undo: false,
            can_redo: false,
            dirty: false,
            document_name: QString::default(),
            resolution: graph.resolution as i32,
            thumb_rev: 0,
            view_rev: 0,
            preview_rev: 0,
            preview_state: QString::from("starting"),
            preview_message: QString::default(),
            status_text: QString::default(),
            error_text: QString::default(),
            export_project: QString::default(),
            export_subfolder: QString::from("materials"),
            langsommar_folder: QString::default(),
            last_export: QString::default(),
            screenshot_path: QString::default(),
            preview_mesh: QString::from("sphere"),
            preview_environment: QString::from("studio"),
            preview_uv_scale: 1.0,
            saved: graph.clone(),
            doc: Document::new(graph),
            path: None,
            backend: None,
            viewed: None,
            settings: Settings::default(),
            yaw: 0.6,
            pitch: -0.35,
            distance: 1.7,
            mcp: None,
        }
    }
}

pub(crate) fn q(s: impl AsRef<str>) -> QString {
    QString::from(s.as_ref())
}

fn node_id(id: i32) -> NodeId {
    NodeId(id as u64)
}

fn local_path(url: &QUrl) -> Option<PathBuf> {
    url.to_local_file().map(|p| PathBuf::from(p.to_string()))
}

impl qobject::Controller {
    /// The graph as the engine sees it: knowing its file's folder, where an image input's
    /// relative path is read from.
    pub(crate) fn graph_for_engine(&self) -> Graph {
        let mut g = self.doc.graph.clone();
        g.base_dir = self.path.as_ref().and_then(|p| p.parent()).map(|d| d.to_path_buf());
        g
    }

    pub fn current_graph_json(&self) -> QString {
        q(self.doc.graph.to_json())
    }

    pub fn test_mouse(&self, kind: i32, x: f64, y: f64, button: i32) {
        qobject::ms_send_mouse(kind, x, y, button);
    }

    pub fn test_key(&self, key: i32) {
        qobject::ms_send_key(key);
    }

    pub fn test_env(&self, name: &QString) -> QString {
        std::env::var(name.to_string()).map(q).unwrap_or_default()
    }

    fn on_event(mut self: Pin<&mut Self>, ev: UiEvent) {
        match ev {
            UiEvent::Image { .. } => unreachable!("images are handled on the worker thread"),
            UiEvent::Evaluated { millis, executed, reused } => {
                let rev = self.thumb_rev() + 1;
                self.as_mut().set_thumb_rev(rev);
                self.as_mut().set_status_text(q(format!(
                    "Updated {executed} nodes in {millis} ms, reused {reused}"
                )));
            }
            UiEvent::Preview(status) => {
                let (state, message) = match status {
                    PreviewStatus::Starting => ("starting", "Starting the game's renderer".to_string()),
                    PreviewStatus::Running { renderer, adapter, unseen } => {
                        let mut msg = format!("{renderer}'s renderer on {adapter}");
                        if !unseen.is_empty() {
                            let names: Vec<&str> = unseen.iter().map(|c| c.label()).collect();
                            msg += &format!(". Not worn in the game, so not shown: {}", names.join(", "));
                        }
                        ("running", msg)
                    }
                    PreviewStatus::Stopped(m) => ("stopped", m),
                };
                self.as_mut().set_preview_state(q(state));
                self.as_mut().set_preview_message(q(message));
            }
            UiEvent::Exported { what, textures } => {
                self.as_mut().set_last_export(q(format!("Exported {what} with {textures} textures")));
                self.as_mut().set_error_text(QString::default());
            }
            UiEvent::Error(m) => self.as_mut().set_error_text(q(m)),
        }
    }

    pub fn start(mut self: Pin<&mut Self>) {
        if self.backend.is_some() {
            return;
        }
        let loaded = Settings::load();
        if let Some(p) = &loaded.export_project {
            self.as_mut().set_export_project(q(p.to_string_lossy()));
        }
        if let Some(s) = &loaded.export_subfolder {
            self.as_mut().set_export_subfolder(q(s));
        }
        if let Some(p) = &loaded.langsommar_folder {
            self.as_mut().set_langsommar_folder(q(p.to_string_lossy()));
        }
        self.as_mut().rust_mut().settings = loaded;
        if let Some(p) = std::env::var_os("MS_SCREENSHOT") {
            self.as_mut().set_screenshot_path(q(p.to_string_lossy()));
        }
        let thread = self.qt_thread();
        let sink = Arc::new(move |ev: UiEvent| {
            let bump = match ev {
                UiEvent::Image { key, width, height, rgba } => {
                    qobject::ms_set_image(&key, width, height, &rgba);
                    // Thumbnails refresh together when the evaluation finishes.
                    match key.as_str() {
                        "preview" => Some(0),
                        "view" => Some(1),
                        _ => None,
                    }
                }
                other => {
                    let _ = thread.queue(move |c: Pin<&mut qobject::Controller>| c.on_event(other));
                    None
                }
            };
            if let Some(which) = bump {
                let _ = thread.queue(move |mut c: Pin<&mut qobject::Controller>| {
                    if which == 0 {
                        let v = c.preview_rev() + 1;
                        c.as_mut().set_preview_rev(v);
                    } else {
                        let v = c.view_rev() + 1;
                        c.as_mut().set_view_rev(v);
                    }
                });
            }
        });
        let backend = Backend::spawn(ms_preview::default_factory(), sink);
        self.as_mut().rust_mut().backend = Some(backend);
        self.as_mut().start_mcp();
        self.as_mut().refresh(true);
    }

    /// Synchronises the UI and re-evaluates after any edit. `structural` re-sends the graph
    /// to QML, which rebuilds the canvas, so a parameter drag must not set it.
    pub(crate) fn refresh(mut self: Pin<&mut Self>, structural: bool) {
        // An edit went through, so any earlier error no longer applies. Callers report a
        // failure after refreshing, so their message stays visible.
        self.as_mut().set_error_text(QString::default());
        let can_undo = self.doc.can_undo();
        let can_redo = self.doc.can_redo();
        let dirty = self.doc.graph != self.saved;
        let res = self.doc.graph.resolution as i32;
        let name = match &self.path {
            Some(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            None => self.doc.graph.name.clone(),
        };
        self.as_mut().set_can_undo(can_undo);
        self.as_mut().set_can_redo(can_redo);
        self.as_mut().set_dirty(dirty);
        self.as_mut().set_resolution(res);
        self.as_mut().set_document_name(q(name));
        if structural {
            // Always notify: moves and parameter drags don't re-send the graph, so after an
            // undo this JSON can equal the last JSON sent while the canvas is out of date.
            let json = self.doc.graph.to_json();
            self.as_mut().rust_mut().graph_json = q(json);
            self.as_mut().graph_json_changed();
        }
        if let Some(b) = &self.backend {
            b.evaluate(self.graph_for_engine(), self.viewed);
        }
    }

    fn fail(self: Pin<&mut Self>, msg: impl std::fmt::Display) {
        self.set_error_text(q(msg.to_string()));
    }

    pub fn add_node(mut self: Pin<&mut Self>, kind: &QString, x: f32, y: f32) -> i32 {
        let kind = kind.to_string();
        let r = self.as_mut().rust_mut().doc.edit(|g| g.add_node(&kind, [x, y]));
        match r {
            Ok(id) => {
                self.as_mut().refresh(true);
                id.0 as i32
            }
            Err(e) => {
                self.fail(e);
                -1
            }
        }
    }

    pub fn duplicate_node(mut self: Pin<&mut Self>, id: i32) -> i32 {
        let r = self.as_mut().rust_mut().doc.edit(|g| {
            let src = g.node(node_id(id)).cloned().ok_or(ms_graph::GraphError::MissingNode(node_id(id)))?;
            let new = g.add_node(&src.kind, [src.pos[0] + 30.0, src.pos[1] + 30.0])?;
            g.node_mut(new).expect("just added").params = src.params;
            Ok::<_, ms_graph::GraphError>(new)
        });
        match r {
            Ok(n) => {
                self.as_mut().refresh(true);
                n.0 as i32
            }
            Err(e) => {
                self.fail(e);
                -1
            }
        }
    }

    pub fn remove_node(mut self: Pin<&mut Self>, id: i32) {
        let _ = self.as_mut().rust_mut().doc.edit(|g| {
            g.remove_node(node_id(id));
            Ok::<_, ()>(())
        });
        self.refresh(true);
    }

    pub fn move_node(mut self: Pin<&mut Self>, id: i32, x: f32, y: f32) {
        let _ = self.as_mut().rust_mut().doc.edit(|g| {
            if let Some(n) = g.node_mut(node_id(id)) {
                n.pos = [x, y];
            }
            Ok::<_, ()>(())
        });
        // Not structural: the canvas already shows the new position.
        self.refresh(false);
    }

    pub fn connect_ports(mut self: Pin<&mut Self>, from: i32, to: i32, port: &QString) {
        let port = port.to_string();
        let r = self.as_mut().rust_mut().doc.edit(|g| g.connect(node_id(from), node_id(to), &port));
        match r {
            Ok(()) => self.refresh(true),
            Err(e) => {
                self.as_mut().refresh(true); // Redraw so the rejected wire disappears.
                self.fail(e)
            }
        }
    }

    pub fn disconnect_port(mut self: Pin<&mut Self>, to: i32, port: &QString) {
        let port = port.to_string();
        let _ = self.as_mut().rust_mut().doc.edit(|g| {
            g.disconnect(node_id(to), &port);
            Ok::<_, ()>(())
        });
        self.refresh(true);
    }

    /// Re-plugging a wire is one undo step, and failure leaves the old wire in place.
    pub fn move_edge(mut self: Pin<&mut Self>, from: i32, old_to: i32, old_port: &QString, new_to: i32, new_port: &QString) {
        let (old_port, new_port) = (old_port.to_string(), new_port.to_string());
        let r = self.as_mut().rust_mut().doc.edit(|g| {
            g.disconnect(node_id(old_to), &old_port);
            g.connect(node_id(from), node_id(new_to), &new_port)
        });
        self.as_mut().refresh(true);
        if let Err(e) = r {
            self.fail(e);
        }
    }

    pub fn set_param(mut self: Pin<&mut Self>, id: i32, name: &QString, json: &QString) {
        let name = name.to_string();
        let value: ParamValue = match serde_json::from_str(&json.to_string()) {
            Ok(v) => v,
            Err(e) => return self.fail(format!("Invalid value for {name}: {e}")),
        };
        // Changing a material output's channel changes the title drawn on the canvas.
        let structural = name == "channel";
        let key = format!("{id}/{name}");
        self.as_mut().rust_mut().doc.edit_merged(&key, |g| {
            if let Some(n) = g.node_mut(node_id(id)) {
                n.params.insert(name, value);
            }
        });
        self.refresh(structural);
    }

    pub fn end_edit(self: Pin<&mut Self>) {
        self.rust_mut().doc.end_merge();
    }

    pub fn set_viewed_node(mut self: Pin<&mut Self>, id: i32) {
        self.as_mut().rust_mut().viewed = (id >= 0).then(|| node_id(id));
        self.refresh(false);
    }

    pub fn undo(mut self: Pin<&mut Self>) {
        if self.as_mut().rust_mut().doc.undo() {
            self.refresh(true);
        }
    }

    pub fn redo(mut self: Pin<&mut Self>) {
        if self.as_mut().rust_mut().doc.redo() {
            self.refresh(true);
        }
    }

    pub(crate) fn load_document(mut self: Pin<&mut Self>, graph: Graph, path: Option<PathBuf>) {
        qobject::ms_clear_images();
        if let Some(b) = &self.backend {
            b.reset_images();
        }
        let mut r = self.as_mut().rust_mut();
        r.saved = graph.clone();
        r.doc = Document::new(graph);
        r.path = path;
        r.viewed = None;
        self.as_mut().set_error_text(QString::default());
        self.refresh(true);
    }

    pub fn new_document(self: Pin<&mut Self>) {
        self.load_document(sample::starter_graph(), None);
    }

    pub fn open_file(mut self: Pin<&mut Self>, url: &QUrl) {
        let Some(path) = local_path(url) else {
            return self.fail("Choose a file on this computer.");
        };
        if let Err(e) = self.as_mut().open_path(path) {
            self.fail(e);
        }
    }

    pub(crate) fn open_path(self: Pin<&mut Self>, path: PathBuf) -> Result<(), String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
        let g = Graph::from_json(&text).map_err(|e| format!("Could not open {}: {e}", path.display()))?;
        self.load_document(g, Some(path));
        Ok(())
    }

    pub(crate) fn write_to(mut self: Pin<&mut Self>, path: PathBuf) -> Result<(), String> {
        let json = self.doc.graph.to_json();
        // Temp file and rename: a failed save must not destroy the previous version.
        let mut tmp = path.clone().into_os_string();
        tmp.push(".tmp");
        let result = std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = result {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("Could not save {}: {e}", path.display()));
        }
        let mut r = self.as_mut().rust_mut();
        r.saved = r.doc.graph.clone();
        r.path = Some(path);
        self.as_mut().set_error_text(QString::default());
        self.refresh(false);
        Ok(())
    }

    fn save_reporting(mut self: Pin<&mut Self>, path: PathBuf) -> bool {
        match self.as_mut().write_to(path) {
            Ok(()) => true,
            Err(e) => {
                self.fail(e);
                false
            }
        }
    }

    pub fn save(self: Pin<&mut Self>) -> bool {
        match self.path.clone() {
            Some(p) => self.save_reporting(p),
            None => false,
        }
    }

    pub fn save_as(self: Pin<&mut Self>, url: &QUrl) -> bool {
        match local_path(url) {
            Some(p) => self.save_reporting(p),
            None => {
                self.fail("Choose a location on this computer.");
                false
            }
        }
    }

    pub fn set_graph_resolution(mut self: Pin<&mut Self>, size: i32) {
        let _ = self.as_mut().rust_mut().doc.edit(|g| {
            g.resolution = size as u32;
            g.validate()
        });
        self.refresh(false);
    }

    pub fn set_mesh(mut self: Pin<&mut Self>, name: &QString) {
        self.as_mut().set_preview_mesh(name.clone());
        if let Some(b) = &self.backend {
            b.set_mesh(name.to_string());
        }
    }

    pub fn set_environment(mut self: Pin<&mut Self>, name: &QString) {
        self.as_mut().set_preview_environment(name.clone());
        if let Some(b) = &self.backend {
            b.set_environment(name.to_string());
        }
    }

    pub(crate) fn send_camera(self: Pin<&mut Self>) {
        if let Some(b) = &self.backend {
            b.set_camera(self.yaw, self.pitch, self.distance);
        }
    }

    pub fn orbit(mut self: Pin<&mut Self>, dx: f32, dy: f32) {
        let mut r = self.as_mut().rust_mut();
        r.yaw -= dx * 0.01;
        r.pitch = (r.pitch - dy * 0.01).clamp(-1.5, 1.5);
        self.send_camera();
    }

    pub fn dolly(mut self: Pin<&mut Self>, amount: f32) {
        let mut r = self.as_mut().rust_mut();
        r.distance = (r.distance * (1.0 - amount * 0.1)).clamp(0.8, 12.0);
        self.send_camera();
    }

    pub fn set_uv_scale(mut self: Pin<&mut Self>, scale: f32) {
        self.as_mut().set_preview_uv_scale(scale);
        if let Some(b) = &self.backend {
            b.set_uv_scale(scale);
        }
    }

    pub fn set_preview_size(self: Pin<&mut Self>, w: i32, h: i32) {
        if let Some(b) = &self.backend {
            b.resize_preview(w.max(16) as u32, h.max(16) as u32);
        }
    }

    pub fn restart_preview(self: Pin<&mut Self>) {
        if let Some(b) = &self.backend {
            b.restart_preview();
        }
    }

    pub(crate) fn persist(mut self: Pin<&mut Self>) {
        if let Err(e) = self.settings.save() {
            self.as_mut().fail(format!("Could not save settings: {e}"));
        }
    }

    pub fn set_export_project_url(mut self: Pin<&mut Self>, url: &QUrl) {
        let Some(path) = local_path(url) else {
            return self.fail("Choose a folder on this computer.");
        };
        self.as_mut().set_export_project(q(path.to_string_lossy()));
        self.as_mut().rust_mut().settings.export_project = Some(path);
        self.persist();
    }

    pub fn export_would_overwrite(&self, subfolder: &QString, name: &QString) -> bool {
        let project = PathBuf::from(self.export_project().to_string());
        let (subfolder, name) = (subfolder.to_string(), name.to_string());
        material_path(&ExportRequest { project: &project, subfolder: &subfolder, name: &name }).exists()
    }

    pub fn export_material(mut self: Pin<&mut Self>, subfolder: &QString, name: &QString) {
        let job = ExportJob {
            graph: self.graph_for_engine(),
            name: name.to_string(),
            target: ExportTarget::Godot { project: PathBuf::from(self.export_project().to_string()), subfolder: subfolder.to_string() },
        };
        self.as_mut().rust_mut().settings.export_subfolder = Some(subfolder.to_string());
        self.as_mut().set_export_subfolder(subfolder.clone());
        self.as_mut().set_last_export(QString::default());
        self.as_mut().persist();
        if let Some(b) = &self.backend {
            b.export(job);
        }
    }

    pub fn set_langsommar_folder_url(mut self: Pin<&mut Self>, url: &QUrl) {
        let Some(path) = local_path(url) else {
            return self.fail("Choose a folder on this computer.");
        };
        self.as_mut().set_langsommar_folder(q(path.to_string_lossy()));
        self.as_mut().rust_mut().settings.langsommar_folder = Some(path);
        self.persist();
    }

    pub fn langsommar_would_overwrite(&self, name: &QString) -> bool {
        let folder = PathBuf::from(self.langsommar_folder().to_string());
        would_overwrite(&LangsommarRequest { folder: &folder, name: &name.to_string() })
    }

    pub fn export_langsommar(mut self: Pin<&mut Self>, name: &QString) {
        let job = ExportJob {
            graph: self.graph_for_engine(),
            name: name.to_string(),
            target: ExportTarget::Langsommar { folder: PathBuf::from(self.langsommar_folder().to_string()) },
        };
        self.as_mut().set_last_export(QString::default());
        if let Some(b) = &self.backend {
            b.export(job);
        }
    }
}
