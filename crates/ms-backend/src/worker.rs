//! Two worker threads. The evaluation thread owns the GPU engine. The preview thread owns the
//! Godot process, which can block for seconds while starting, so slow Godot startup never
//! stalls evaluation and neither thread ever blocks the UI.
use ms_engine::{Engine, Image8};
use ms_godot::{collect_maps, export_material, find_godot, ExportReport, ExportRequest, Frame, Map, Preview, PreviewEvent, Renderer};
use ms_graph::{Channel, Graph, NodeId};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const THUMB_SIZE: u32 = 128;

#[derive(Clone, Debug, PartialEq)]
pub enum PreviewStatus {
    Starting(Renderer),
    Running { renderer: Renderer, method: String, driver: String, adapter: String, version: String },
    /// Godot is missing or stopped. The message says what to do.
    Stopped(String),
}

#[derive(Debug)]
pub enum UiEvent {
    /// An image to show. Keys are `preview`, `view` and `thumb/<node id>`.
    Image { key: String, width: u32, height: u32, rgba: Vec<u8> },
    /// One evaluation finished and its images have been delivered.
    Evaluated { millis: u128, executed: usize, reused: usize },
    Preview(PreviewStatus),
    Exported { res_path: String, textures: usize },
    Error(String),
}

pub struct ExportJob {
    pub graph: Graph,
    pub project: PathBuf,
    pub subfolder: String,
    pub name: String,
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
    Renderer(Renderer),
    Mesh(String),
    Env(String),
    Camera(f32, f32, f32),
    Uv(f32),
    Resize(u32, u32),
    GodotPath(Option<PathBuf>),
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
    /// Waits for the workers, so that the Godot process has been stopped and its temporary
    /// textures removed before the application exits.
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
    pub fn spawn(renderer: Renderer, godot_path: Option<PathBuf>, sink: Sink) -> Backend {
        let (eval, eval_rx) = channel();
        let (preview, preview_rx) = channel();
        let to_preview = preview.clone();
        let s = sink.clone();
        let threads = vec![
            std::thread::Builder::new()
                .name("ms-eval".into())
                .spawn(move || eval_thread(eval_rx, to_preview, s))
                .expect("thread start"),
            std::thread::Builder::new()
                .name("ms-preview".into())
                .spawn(move || preview_thread(preview_rx, renderer, godot_path, sink))
                .expect("thread start"),
        ];
        Backend { eval, preview, threads }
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
    pub fn set_renderer(&self, r: Renderer) {
        let _ = self.preview.send(PreviewCmd::Renderer(r));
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
    pub fn set_godot_path(&self, p: Option<PathBuf>) {
        let _ = self.preview.send(PreviewCmd::GodotPath(p));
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
            let result = engine.evaluate(&job.graph).map_err(ms_godot::GodotError::from).and_then(|_| {
                export_material(engine, &job.graph, &ExportRequest {
                    project: &job.project,
                    subfolder: &job.subfolder,
                    name: &job.name,
                })
            });
            match result {
                Ok(r) => {
                    sink(UiEvent::Exported { res_path: r.res_path.clone(), textures: r.textures.len() });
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
    renderer: Renderer,
    godot_path: Option<PathBuf>,
    material: Option<(Vec<Map>, bool)>,
    mesh: String,
    env: String,
    camera: Option<(f32, f32, f32)>,
    uv: f32,
    size: Option<(u32, u32)>,
}

/// A capture waits for a frame drawn after its sync point, then for the drawing to stop:
/// an environment change takes several frames to settle.
struct Capture {
    reply: Reply<Frame>,
    generation: u32,
    frame: Option<Frame>,
    last_frame: Instant,
    deadline: Instant,
}

const CAPTURE_QUIET: Duration = Duration::from_millis(250);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(30);

fn start_preview(st: &PreviewState, sink: &Sink) -> Option<Preview> {
    sink(UiEvent::Preview(PreviewStatus::Starting(st.renderer)));
    let godot = match find_godot(st.godot_path.as_deref()) {
        Ok(g) => g,
        Err(e) => {
            sink(UiEvent::Preview(PreviewStatus::Stopped(e.to_string())));
            return None;
        }
    };
    match Preview::start(&godot, st.renderer) {
        Ok(mut p) => {
            let i = p.info().clone();
            let _ = p.set_mesh(&st.mesh);
            let _ = p.set_environment(&st.env);
            let _ = p.set_uv_scale(st.uv);
            if let Some((y, a, d)) = st.camera {
                let _ = p.set_camera(y, a, d);
            }
            if let Some((w, h)) = st.size {
                let _ = p.resize(w, h);
            }
            if let Some((maps, opacity)) = &st.material {
                let _ = p.set_material(maps, *opacity);
            }
            sink(UiEvent::Preview(PreviewStatus::Running {
                renderer: st.renderer,
                method: i.method,
                driver: i.driver,
                adapter: i.adapter,
                version: i.version,
            }));
            Some(p)
        }
        Err(e) => {
            sink(UiEvent::Preview(PreviewStatus::Stopped(e.to_string())));
            None
        }
    }
}

fn preview_thread(rx: Receiver<PreviewCmd>, renderer: Renderer, godot_path: Option<PathBuf>, sink: Sink) {
    let mut st = PreviewState {
        renderer,
        godot_path,
        material: None,
        mesh: "sphere".into(),
        env: "studio".into(),
        camera: None,
        uv: 1.0,
        size: None,
    };
    let mut preview = start_preview(&st, &sink);
    let mut captures: Vec<Capture> = Vec::new();
    loop {
        let cmd = match rx.recv_timeout(Duration::from_millis(4)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if let Some(cmd) = cmd {
            let mut restart = false;
            let mut failed = None;
            match cmd {
                PreviewCmd::Material(maps, opacity) => {
                    if let Some(p) = &mut preview {
                        failed = p.set_material(&maps, opacity).err();
                    }
                    st.material = Some((maps, opacity));
                }
                PreviewCmd::Renderer(r) => {
                    restart = r != st.renderer || preview.is_none();
                    st.renderer = r;
                }
                PreviewCmd::Mesh(m) => {
                    if let Some(p) = &mut preview {
                        failed = p.set_mesh(&m).err();
                    }
                    st.mesh = m;
                }
                PreviewCmd::Env(e) => {
                    if let Some(p) = &mut preview {
                        failed = p.set_environment(&e).err();
                    }
                    st.env = e;
                }
                PreviewCmd::Camera(y, a, d) => {
                    if let Some(p) = &mut preview {
                        failed = p.set_camera(y, a, d).err();
                    }
                    st.camera = Some((y, a, d));
                }
                PreviewCmd::Uv(u) => {
                    if let Some(p) = &mut preview {
                        failed = p.set_uv_scale(u).err();
                    }
                    st.uv = u;
                }
                PreviewCmd::Resize(w, h) => {
                    if let Some(p) = &mut preview {
                        failed = p.resize(w, h).err();
                    }
                    st.size = Some((w, h));
                }
                PreviewCmd::GodotPath(path) => {
                    st.godot_path = path;
                    restart = true;
                }
                PreviewCmd::Restart => restart = true,
                PreviewCmd::Capture(reply) => match &mut preview {
                    Some(p) => match p.sync() {
                        Ok(generation) => {
                            let now = Instant::now();
                            captures.push(Capture { reply, generation, frame: None, last_frame: now, deadline: now + CAPTURE_TIMEOUT });
                        }
                        Err(e) => {
                            let _ = reply.send(Err(e.to_string()));
                            failed = Some(e);
                        }
                    },
                    None => {
                        let _ = reply.send(Err("The 3D preview is not running. Restart it, or check that Godot 4 is installed.".into()));
                    }
                },
            }
            if let Some(e) = failed {
                preview = None;
                sink(UiEvent::Preview(PreviewStatus::Stopped(format!("{e}. Restart the preview to continue."))));
            }
            if restart {
                drop(preview.take()); // Stops the old process before the new one starts.
                preview = start_preview(&st, &sink);
                // Generations restart with the process, so captures need a new sync point.
                for c in &mut captures {
                    c.frame = None;
                    match preview.as_mut().map(|p| p.sync()) {
                        Some(Ok(g)) => c.generation = g,
                        _ => c.deadline = Instant::now(),
                    }
                }
            }
        }
        let mut exited = None;
        if let Some(p) = &preview {
            // Only the newest frame is worth showing if several arrived.
            let mut newest = None;
            while let Ok(ev) = p.events().try_recv() {
                match ev {
                    PreviewEvent::Frame(f) => {
                        for c in captures.iter_mut().filter(|c| f.generation >= c.generation) {
                            c.frame = Some(f.clone());
                            c.last_frame = Instant::now();
                        }
                        newest = Some(f)
                    }
                    PreviewEvent::Log(l) => {
                        if l.contains("ERROR") {
                            eprintln!("[godot] {l}");
                        }
                    }
                    PreviewEvent::Exited(reason) => exited = Some(reason),
                }
            }
            if let Some(f) = newest {
                sink(UiEvent::Image { key: "preview".into(), width: f.width, height: f.height, rgba: f.rgba });
            }
        }
        let now = Instant::now();
        captures.retain_mut(|c| {
            if c.frame.is_some() && now - c.last_frame > CAPTURE_QUIET {
                let _ = c.reply.send(Ok(c.frame.take().unwrap()));
                false
            } else if now > c.deadline || preview.is_none() {
                let _ = c.reply.send(Err("The 3D preview did not finish drawing. Check its status, then try again.".into()));
                false
            } else {
                true
            }
        });
        if let Some(reason) = exited {
            preview = None;
            sink(UiEvent::Preview(PreviewStatus::Stopped(format!("Godot stopped unexpectedly ({reason}). Restart the preview to continue."))));
        }
    }
}
