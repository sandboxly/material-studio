//! Two worker threads. The evaluation thread owns the graph engine's GPU device. The preview
//! thread owns the 3D preview's renderer (Langsommar's, in this process on a device of its own:
//! ms-preview), so drawing the preview never stalls evaluation and neither thread ever blocks
//! the UI.
use ms_engine::{collect_maps, Engine, Image8, Map};
use ms_export::langsommar::LangsommarReport;
use ms_export::{export_langsommar, export_material, ExportError, ExportRequest, LangsommarRequest};
use ms_graph::{Channel, Graph, NodeId};
use ms_preview::{Factory, Frame, PreviewRenderer};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const THUMB_SIZE: u32 = 128;

#[derive(Clone, Debug, PartialEq)]
pub enum PreviewStatus {
    Starting,
    /// `unseen`: connected channels the renderer does not show (the game does not wear them).
    Running { renderer: String, adapter: String, unseen: Vec<Channel> },
    /// The renderer could not start or failed. The message says what happened.
    Stopped(String),
}

#[derive(Debug)]
pub enum UiEvent {
    /// An image to show. Keys are `preview`, `view` and `thumb/<node id>`.
    Image { key: String, width: u32, height: u32, rgba: Vec<u8> },
    /// One evaluation finished and its images have been delivered.
    Evaluated { millis: u128, executed: usize, reused: usize },
    Preview(PreviewStatus),
    /// `what`: where it went (a `res://` path, or the game set's folder and name).
    Exported { what: String, textures: usize },
    Error(String),
}

pub struct ExportJob {
    pub graph: Graph,
    pub name: String,
    pub target: ExportTarget,
}

/// Where an export goes.
#[derive(Clone, Debug)]
pub enum ExportTarget {
    /// A `.tres` and its PNGs in a Godot project's folder.
    Godot { project: PathBuf, subfolder: String },
    /// Langsommar's map set (`<name>_<map>.png`) in any folder.
    Langsommar { folder: PathBuf },
}

#[derive(Debug)]
pub enum ExportReport {
    Godot(ms_export::ExportReport),
    Langsommar(LangsommarReport),
}

impl ExportReport {
    /// What the status line says it wrote.
    pub fn summary(&self) -> (String, usize) {
        match self {
            ExportReport::Godot(r) => (r.res_path.clone(), r.textures.len()),
            ExportReport::Langsommar(r) => {
                let set = r.textures.first().and_then(|p| p.parent()).map(|d| d.display().to_string()).unwrap_or_default();
                (format!("the Langsommar set in {set}"), r.textures.len())
            }
        }
    }
}

/// Answers a request made by `Backend` on behalf of a caller that waits for it.
pub type Reply<T> = Sender<Result<T, String>>;

enum EvalCmd {
    Evaluate { graph: Graph, view: Option<NodeId> },
    Export(ExportJob, Option<Reply<ExportReport>>),
    ResetImages,
    Read { graph: Graph, node: NodeId, size: u32, reply: Reply<Image8> },
    /// Goes on to the preview once every evaluation queued before it has been delivered.
    Capture(Reply<Frame>),
    /// Answers once every evaluation queued before it has been delivered.
    Settled(Reply<()>),
}

enum PreviewCmd {
    Material(Vec<Map>, bool),
    Mesh(String),
    Env(String),
    Camera(f32, f32, f32),
    Uv(f32),
    Resize(u32, u32),
    Restart,
    Capture(Reply<Frame>),
}

type Sink = Arc<dyn Fn(UiEvent) + Send + Sync>;

pub struct Backend {
    eval: Sender<EvalCmd>,
    preview: Sender<PreviewCmd>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Drop for Backend {
    /// Waits for the workers, so that the preview's GPU resources are released before the
    /// application exits.
    fn drop(&mut self) {
        // Replacing the senders disconnects the channels, which ends the worker loops.
        self.eval = channel().0;
        self.preview = channel().0;
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

impl Backend {
    /// Starts the workers. `sink` receives events on worker threads and must be thread-safe.
    /// `preview` makes the 3D preview's renderer (`ms_preview::default_factory()` in the app).
    pub fn spawn(preview: Factory, sink: Sink) -> Backend {
        let (eval, eval_rx) = channel();
        let (to_preview_tx, preview_rx) = channel();
        let to_preview = to_preview_tx.clone();
        let s = sink.clone();
        let threads = vec![
            std::thread::Builder::new()
                .name("ms-eval".into())
                .spawn(move || eval_thread(eval_rx, to_preview, s))
                .expect("thread start"),
            std::thread::Builder::new()
                .name("ms-preview".into())
                .spawn(move || preview_thread(preview_rx, preview, sink))
                .expect("thread start"),
        ];
        Backend { eval, preview: to_preview_tx, threads }
    }

    pub fn evaluate(&self, graph: Graph, view: Option<NodeId>) {
        let _ = self.eval.send(EvalCmd::Evaluate { graph, view });
    }
    pub fn export(&self, job: ExportJob) {
        let _ = self.eval.send(EvalCmd::Export(job, None));
    }
    /// Like `export`, and also answers the caller. The UI still receives `Exported` or `Error`.
    pub fn export_with_reply(&self, job: ExportJob) -> Receiver<Result<ExportReport, String>> {
        let (tx, rx) = channel();
        let _ = self.eval.send(EvalCmd::Export(job, Some(tx)));
        rx
    }
    /// A node's output, at most `size` pixels square. Evaluates `graph` first; unchanged nodes
    /// come from the cache, so this costs little when the graph was just evaluated.
    pub fn read_image(&self, graph: Graph, node: NodeId, size: u32) -> Receiver<Result<Image8, String>> {
        let (tx, rx) = channel();
        let _ = self.eval.send(EvalCmd::Read { graph, node, size, reply: tx });
        rx
    }
    /// Answers once evaluations queued before this call have finished and their images have
    /// gone to the sink.
    pub fn settled(&self) -> Receiver<Result<(), String>> {
        let (tx, rx) = channel();
        let _ = self.eval.send(EvalCmd::Settled(tx));
        rx
    }
    /// The preview once it has finished drawing everything requested before this call,
    /// including the material from evaluations that are still queued.
    pub fn capture_preview(&self) -> Receiver<Result<Frame, String>> {
        let (tx, rx) = channel();
        let _ = self.eval.send(EvalCmd::Capture(tx));
        rx
    }
    /// Call when node ids stop meaning the same thing, i.e. a different document was loaded.
    pub fn reset_images(&self) {
        let _ = self.eval.send(EvalCmd::ResetImages);
    }
    pub fn set_mesh(&self, name: String) {
        let _ = self.preview.send(PreviewCmd::Mesh(name));
    }
    pub fn set_environment(&self, name: String) {
        let _ = self.preview.send(PreviewCmd::Env(name));
    }
    pub fn set_camera(&self, yaw: f32, pitch: f32, distance: f32) {
        let _ = self.preview.send(PreviewCmd::Camera(yaw, pitch, distance));
    }
    pub fn set_uv_scale(&self, s: f32) {
        let _ = self.preview.send(PreviewCmd::Uv(s));
    }
    pub fn resize_preview(&self, w: u32, h: u32) {
        let _ = self.preview.send(PreviewCmd::Resize(w, h));
    }
    pub fn restart_preview(&self) {
        let _ = self.preview.send(PreviewCmd::Restart);
    }
}

fn eval_thread(rx: Receiver<EvalCmd>, preview: Sender<PreviewCmd>, sink: Sink) {
    let mut engine = match Engine::new() {
        Ok(e) => e,
        Err(e) => {
            sink(UiEvent::Error(format!("Material Studio cannot run node graphs on this machine: {e}")));
            return;
        }
    };
    let mut thumbs: HashMap<NodeId, u64> = HashMap::new();
    let mut last_view: Option<(NodeId, u64)> = None;
    let mut last_outputs: Option<Vec<(Channel, u64)>> = None;

    while let Ok(first) = rx.recv() {
        // A slider drag queues many evaluations and only the newest matters. Exports and
        // resets must all still happen, in order, and must not swallow a pending evaluation.
        let mut newest = None;
        for cmd in std::iter::once(first).chain(rx.try_iter()) {
            match cmd {
                EvalCmd::Evaluate { graph, view } => newest = Some((graph, view)),
                EvalCmd::Capture(reply) => {
                    // The capture must show the newest graph, so deliver it first.
                    if let Some((graph, view)) = newest.take() {
                        evaluate(&mut engine, &graph, view, &mut thumbs, &mut last_view, &mut last_outputs, &preview, &sink);
                    }
                    let _ = preview.send(PreviewCmd::Capture(reply));
                }
                EvalCmd::Settled(reply) => {
                    if let Some((graph, view)) = newest.take() {
                        evaluate(&mut engine, &graph, view, &mut thumbs, &mut last_view, &mut last_outputs, &preview, &sink);
                    }
                    let _ = reply.send(Ok(()));
                }
                other => handle_other(other, &mut engine, &mut thumbs, &mut last_view, &mut last_outputs, &sink),
            }
        }
        if let Some((graph, view)) = newest {
            evaluate(&mut engine, &graph, view, &mut thumbs, &mut last_view, &mut last_outputs, &preview, &sink);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate(
    engine: &mut Engine,
    graph: &Graph,
    view: Option<NodeId>,
    thumbs: &mut HashMap<NodeId, u64>,
    last_view: &mut Option<(NodeId, u64)>,
    last_outputs: &mut Option<Vec<(Channel, u64)>>,
    preview: &Sender<PreviewCmd>,
    sink: &Sink,
) {
    let start = Instant::now();
    match engine.evaluate(graph) {
        Ok(stats) => {
            deliver(engine, graph, view, thumbs, last_view, last_outputs, preview, sink);
            sink(UiEvent::Evaluated { millis: start.elapsed().as_millis(), executed: stats.executed, reused: stats.reused });
        }
        Err(e) => sink(UiEvent::Error(e.to_string())),
    }
}

fn handle_other(
    cmd: EvalCmd,
    engine: &mut Engine,
    thumbs: &mut HashMap<NodeId, u64>,
    last_view: &mut Option<(NodeId, u64)>,
    last_outputs: &mut Option<Vec<(Channel, u64)>>,
    sink: &Sink,
) {
    match cmd {
        EvalCmd::Evaluate { .. } | EvalCmd::Capture(_) | EvalCmd::Settled(_) => unreachable!("handled by the caller"),
        EvalCmd::Read { graph, node, size, reply } => {
            let r = engine.evaluate(&graph).and_then(|_| engine.read_thumbnail(node, size));
            let _ = reply.send(r.map_err(|e| e.to_string()));
        }
        EvalCmd::ResetImages => {
            thumbs.clear();
            *last_view = None;
            *last_outputs = None;
        }
        EvalCmd::Export(job, reply) => {
            let result = engine.evaluate(&job.graph).map_err(ExportError::from).and_then(|_| match &job.target {
                ExportTarget::Godot { project, subfolder } => {
                    export_material(engine, &job.graph, &ExportRequest { project, subfolder, name: &job.name }).map(ExportReport::Godot)
                }
                ExportTarget::Langsommar { folder } => {
                    export_langsommar(engine, &job.graph, &LangsommarRequest { folder, name: &job.name }).map(ExportReport::Langsommar)
                }
            });
            match result {
                Ok(r) => {
                    let (what, textures) = r.summary();
                    sink(UiEvent::Exported { what, textures });
                    if let Some(reply) = reply {
                        let _ = reply.send(Ok(r));
                    }
                }
                Err(e) => {
                    sink(UiEvent::Error(e.to_string()));
                    if let Some(reply) = reply {
                        let _ = reply.send(Err(e.to_string()));
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn deliver(
    engine: &mut Engine,
    graph: &Graph,
    view: Option<NodeId>,
    thumbs: &mut HashMap<NodeId, u64>,
    last_view: &mut Option<(NodeId, u64)>,
    last_outputs: &mut Option<Vec<(Channel, u64)>>,
    preview: &Sender<PreviewCmd>,
    sink: &Sink,
) {
    for node in &graph.nodes {
        let Some(hash) = engine.node_hash(node.id) else {
            // E.g. an output node that was just disconnected: clear its old image.
            if thumbs.remove(&node.id).is_some() {
                sink(blank(format!("thumb/{}", node.id.0)));
            }
            continue;
        };
        if thumbs.get(&node.id) == Some(&hash) {
            continue;
        }
        match engine.read_thumbnail(node.id, THUMB_SIZE) {
            Ok(img) => {
                thumbs.insert(node.id, hash);
                sink(UiEvent::Image { key: format!("thumb/{}", node.id.0), width: img.width, height: img.height, rgba: img.rgba });
            }
            Err(e) => sink(UiEvent::Error(e.to_string())),
        }
    }

    let view_state = view.and_then(|id| engine.node_hash(id).map(|h| (id, h)));
    if view_state != *last_view {
        if let Some((id, _)) = view_state {
            match engine.read(id) {
                Ok(img) => {
                    let img = img.to_image8();
                    sink(UiEvent::Image { key: "view".into(), width: img.width, height: img.height, rgba: img.rgba });
                }
                Err(e) => sink(UiEvent::Error(e.to_string())),
            }
        } else {
            sink(blank("view".into()));
        }
        *last_view = view_state;
    }

    // Reading every map back is the expensive step, so do it only if an output changed.
    let outputs: Vec<(Channel, u64)> = Channel::ALL
        .iter()
        .filter_map(|c| {
            let node = graph.output_for(*c)?;
            Some((*c, engine.node_hash(node.id)?))
        })
        .collect();
    if last_outputs.as_ref() != Some(&outputs) {
        match collect_maps(engine, graph) {
            Ok((maps, opacity)) => {
                let _ = preview.send(PreviewCmd::Material(maps, opacity));
            }
            Err(e) => sink(UiEvent::Error(e.to_string())),
        }
        *last_outputs = Some(outputs);
    }
}

fn blank(key: String) -> UiEvent {
    UiEvent::Image { key, width: 1, height: 1, rgba: vec![0; 4] }
}

/// State that must survive a preview restart.
struct PreviewState {
    material: Option<(Vec<Map>, bool)>,
    mesh: String,
    env: String,
    camera: Option<(f32, f32, f32)>,
    uv: f32,
    size: Option<(u32, u32)>,
}

/// Makes the renderer and gives it everything asked for so far.
fn start_preview(make: &Factory, st: &PreviewState, sink: &Sink) -> Option<Box<dyn PreviewRenderer>> {
    sink(UiEvent::Preview(PreviewStatus::Starting));
    let mut p = match make() {
        Ok(p) => p,
        Err(e) => {
            sink(UiEvent::Preview(PreviewStatus::Stopped(e)));
            return None;
        }
    };
    p.set_mesh(&st.mesh);
    p.set_environment(&st.env);
    p.set_uv_scale(st.uv);
    if let Some((y, a, d)) = st.camera {
        p.set_camera(y, a, d);
    }
    if let Some((w, h)) = st.size {
        p.resize(w, h);
    }
    if let Some((maps, opacity)) = &st.material {
        if let Err(e) = p.set_material(maps, *opacity) {
            sink(UiEvent::Error(e));
        }
    }
    sink(UiEvent::Preview(running(p.as_ref(), st)));
    Some(p)
}

/// The running status, naming the connected channels this renderer does not show.
fn running(p: &dyn PreviewRenderer, st: &PreviewState) -> PreviewStatus {
    let i = p.info();
    let connected: Vec<Channel> = st.material.as_ref().map(|(m, opacity)| {
        let mut c: Vec<Channel> = m.iter().map(|m| m.channel).collect();
        if *opacity {
            c.push(Channel::Opacity);
        }
        c
    }).unwrap_or_default();
    PreviewStatus::Running { renderer: i.renderer, adapter: i.adapter, unseen: i.unseen.into_iter().filter(|c| connected.contains(c)).collect() }
}

/// Owns the renderer. Draws while the view settles after a change (each frame to the window),
/// then waits for the next command; a capture is answered with the settled frame.
fn preview_thread(rx: Receiver<PreviewCmd>, make: Factory, sink: Sink) {
    let mut st = PreviewState { material: None, mesh: "sphere".into(), env: "studio".into(), camera: None, uv: 1.0, size: None };
    let mut preview = start_preview(&make, &st, &sink);
    let mut captures: Vec<Reply<Frame>> = Vec::new();
    let mut last: Option<Frame> = None;
    let mut settling = true;
    loop {
        // Drawing: take what has come and draw on. Settled: wait for the next command.
        let first = if settling && preview.is_some() {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => return,
            }
        } else {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(c) => Some(c),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
        let mut restart = false;
        for cmd in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            settling = true;
            let p = preview.as_mut();
            match cmd {
                PreviewCmd::Material(maps, opacity) => {
                    if let Some(p) = p {
                        if let Err(e) = p.set_material(&maps, opacity) {
                            sink(UiEvent::Error(e));
                        }
                    }
                    st.material = Some((maps, opacity));
                    if let Some(p) = &preview {
                        sink(UiEvent::Preview(running(p.as_ref(), &st)));
                    }
                }
                PreviewCmd::Mesh(m) => {
                    if let Some(p) = p {
                        p.set_mesh(&m);
                    }
                    st.mesh = m;
                }
                PreviewCmd::Env(e) => {
                    if let Some(p) = p {
                        p.set_environment(&e);
                    }
                    st.env = e;
                }
                PreviewCmd::Camera(y, a, d) => {
                    if let Some(p) = p {
                        p.set_camera(y, a, d);
                    }
                    st.camera = Some((y, a, d));
                }
                PreviewCmd::Uv(u) => {
                    if let Some(p) = p {
                        p.set_uv_scale(u);
                    }
                    st.uv = u;
                }
                PreviewCmd::Resize(w, h) => {
                    if let Some(p) = p {
                        p.resize(w, h);
                    }
                    st.size = Some((w, h));
                }
                PreviewCmd::Restart => restart = true,
                PreviewCmd::Capture(reply) => {
                    if preview.is_some() {
                        captures.push(reply);
                    } else {
                        let _ = reply.send(Err("The 3D preview is not running. Restart it and check its status line.".into()));
                    }
                }
            }
        }
        if restart {
            drop(preview.take()); // Releases the old device before the new one is made.
            last = None;
            preview = start_preview(&make, &st, &sink);
        }
        let Some(p) = preview.as_mut() else {
            for c in captures.drain(..) {
                let _ = c.send(Err("The 3D preview stopped. Restart it and check its status line.".into()));
            }
            settling = false;
            continue;
        };
        if !settling {
            continue;
        }
        match p.frame() {
            Ok(Some(f)) => {
                sink(UiEvent::Image { key: "preview".into(), width: f.width, height: f.height, rgba: f.rgba.clone() });
                last = Some(f);
            }
            Ok(None) => {
                settling = false;
                for c in captures.drain(..) {
                    let _ = c.send(last.clone().ok_or_else(|| "The 3D preview has drawn nothing yet.".to_string()));
                }
            }
            Err(e) => {
                preview = None;
                sink(UiEvent::Preview(PreviewStatus::Stopped(format!("The 3D preview failed: {e}. Restart it to continue."))));
            }
        }
    }
}
