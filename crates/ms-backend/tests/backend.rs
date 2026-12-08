use ms_backend::sample::starter_graph;
use ms_backend::worker::PreviewStatus;
use ms_backend::*;
use ms_engine::Map;
use ms_graph::{Channel, Graph};
use ms_preview::{Factory, Frame, PreviewInfo, PreviewRenderer};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A stand-in renderer: each frame is one flat colour, the albedo's first pixel, so a test can
/// tell which material a frame shows. It settles after three frames, as a real one does after
/// its antialiasing has converged; `log` records what it was told.
struct Fake {
    log: Arc<Mutex<Vec<String>>>,
    colour: [u8; 4],
    size: (u32, u32),
    pending: u32,
}

impl PreviewRenderer for Fake {
    fn info(&self) -> PreviewInfo {
        PreviewInfo { renderer: "Fake".into(), adapter: "none".into(), unseen: vec![Channel::Height] }
    }
    fn set_material(&mut self, maps: &[Map], _: bool) -> Result<(), String> {
        let base = maps.iter().find(|m| m.channel == Channel::BaseColor).ok_or("no albedo")?;
        self.colour.copy_from_slice(&base.image.rgba[..4]);
        self.pending = 3;
        Ok(())
    }
    fn set_mesh(&mut self, name: &str) {
        self.log.lock().unwrap().push(format!("mesh {name}"));
        self.pending = 3;
    }
    fn set_environment(&mut self, name: &str) {
        self.log.lock().unwrap().push(format!("env {name}"));
        self.pending = 3;
    }
    fn set_camera(&mut self, _: f32, _: f32, _: f32) {
        self.pending = 3;
    }
    fn set_uv_scale(&mut self, _: f32) {
        self.pending = 3;
    }
    fn resize(&mut self, w: u32, h: u32) {
        self.size = (w, h);
        self.pending = 3;
    }
    fn frame(&mut self) -> Result<Option<Frame>, String> {
        if self.pending == 0 {
            return Ok(None);
        }
        self.pending -= 1;
        let (w, h) = self.size;
        Ok(Some(Frame { width: w, height: h, rgba: self.colour.repeat((w * h) as usize) }))
    }
}

fn fake() -> (Factory, Arc<Mutex<Vec<String>>>, Arc<Mutex<u32>>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let made = Arc::new(Mutex::new(0));
    let (l, m) = (log.clone(), made.clone());
    let f: Factory = Arc::new(move || {
        *m.lock().unwrap() += 1;
        Ok(Box::new(Fake { log: l.clone(), colour: [0, 0, 0, 255], size: (8, 8), pending: 3 }) as Box<dyn PreviewRenderer>)
    });
    (f, log, made)
}

fn broken() -> Factory {
    Arc::new(|| Err("no GPU for the preview".to_string()))
}

fn spawn(preview: Factory) -> (Backend, Receiver<UiEvent>) {
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let b = Backend::spawn(preview, Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    }));
    (b, rx)
}

fn wait(rx: &Receiver<UiEvent>, what: &str, mut pred: impl FnMut(&UiEvent) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Ok(e) = rx.recv_timeout(Duration::from_millis(200)) {
            if let UiEvent::Error(m) = &e {
                seen.push(m.clone());
            }
            if pred(&e) {
                return;
            }
        }
    }
    panic!("timed out waiting for {what}; errors: {seen:?}");
}

fn godot(project: &std::path::Path, subfolder: &str) -> ExportTarget {
    ExportTarget::Godot { project: project.into(), subfolder: subfolder.into() }
}

#[test]
fn catalogue_is_valid_json_covering_every_node() {
    let v: serde_json::Value = serde_json::from_str(&catalogue::catalogue_json()).unwrap();
    assert_eq!(v.as_array().unwrap().len(), ms_graph::all_defs().len());
}

#[test]
fn starter_graph_is_valid_and_survives_a_file_round_trip() {
    let g = starter_graph();
    assert_eq!(Graph::from_json(&g.to_json()).unwrap(), g);
}

#[test]
fn starter_graph_reaches_thumbnails_the_view_and_the_preview() {
    let (f, _, _) = fake();
    let (b, rx) = spawn(f);
    let g = starter_graph();
    let n = g.nodes.len();
    let (view, ids): (_, Vec<_>) = (g.nodes[0].id, g.nodes.iter().map(|x| x.id).collect());
    b.evaluate(g, Some(view));
    let mut thumbs = std::collections::HashSet::new();
    let mut got_view = false;
    wait(&rx, "thumbnails and 2D view", |e| {
        if let UiEvent::Image { key, .. } = e {
            if let Some(id) = key.strip_prefix("thumb/") { thumbs.insert(id.to_string()); }
            if key == "view" { got_view = true; }
        }
        matches!(e, UiEvent::Evaluated { .. })
    });
    assert!(got_view);
    // Output nodes forward their input, so each one still gets its own thumbnail.
    assert_eq!(thumbs.len(), n, "ids {ids:?}, thumbs {thumbs:?}");

    wait(&rx, "a preview frame", |e| matches!(e, UiEvent::Image { key, .. } if key == "preview"));
}

#[test]
fn preview_settings_survive_a_restart() {
    let (f, log, made) = fake();
    let (b, rx) = spawn(f);
    b.set_mesh("torus".into());
    b.set_environment("backlit".into());
    wait(&rx, "running", |e| matches!(e, UiEvent::Preview(PreviewStatus::Running { .. })));
    b.restart_preview();
    wait(&rx, "running again", |e| matches!(e, UiEvent::Preview(PreviewStatus::Running { .. })));
    b.settled().recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
    let _ = b.capture_preview().recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(*made.lock().unwrap(), 2);
    let log = log.lock().unwrap().clone();
    // The second renderer was told the settings the first one had.
    let second: Vec<_> = log.iter().skip_while(|l| *l != "env backlit").skip(1).cloned().collect();
    assert!(second.contains(&"mesh torus".to_string()) && second.contains(&"env backlit".to_string()), "{log:?}");
}

#[test]
fn status_names_connected_channels_the_renderer_does_not_show() {
    let (f, _, _) = fake();
    let (b, rx) = spawn(f);
    let mut g = Graph { resolution: 32, ..Graph::default() };
    let c = g.add_node("uniform_color", [0.0, 0.0]).unwrap();
    let o = g.add_node("output", [0.0, 0.0]).unwrap();
    g.connect(c, o, "input").unwrap();
    let h = g.add_node("perlin", [0.0, 0.0]).unwrap();
    let ho = g.add_node("output", [0.0, 0.0]).unwrap();
    g.node_mut(ho).unwrap().params.insert("channel".into(), ms_graph::ParamValue::Int(Channel::Height as i32));
    g.connect(h, ho, "input").unwrap();
    b.evaluate(g, None);
    wait(&rx, "unseen height", |e| matches!(e, UiEvent::Preview(PreviewStatus::Running { unseen, .. }) if unseen == &vec![Channel::Height]));
}

#[test]
fn a_preview_that_cannot_start_reports_stopped_and_evaluation_still_works() {
    let (b, rx) = spawn(broken());
    let mut stopped = false;
    let g = starter_graph();
    b.evaluate(g, None);
    wait(&rx, "evaluation without a preview", |e| {
        if matches!(e, UiEvent::Preview(PreviewStatus::Stopped(_))) { stopped = true; }
        matches!(e, UiEvent::Evaluated { .. })
    });
    if !stopped {
        wait(&rx, "stopped status", |e| matches!(e, UiEvent::Preview(PreviewStatus::Stopped(_))));
    }
}

#[test]
fn export_job_writes_into_project_and_errors_are_reported() {
    let (b, rx) = spawn(broken());
    let d = tempfile::tempdir().unwrap();
    b.export(ExportJob { graph: starter_graph(), name: "x".into(), target: godot(d.path(), "m") });
    wait(&rx, "not-a-project error", |e| matches!(e, UiEvent::Error(m) if m.contains("project.godot")));
    std::fs::write(d.path().join("project.godot"), "config_version=5\n").unwrap();
    let mut res = String::new();
    b.export(ExportJob { graph: starter_graph(), name: "x".into(), target: godot(d.path(), "m") });
    wait(&rx, "export", |e| {
        if let UiEvent::Exported { what, textures } = e {
            assert_eq!(*textures, 4);
            res = what.clone();
            return true;
        }
        false
    });
    assert_eq!(res, "res://m/x.tres");
    assert!(d.path().join("m/x_albedo.png").is_file());
}

#[test]
fn langsommar_export_writes_the_game_set_anywhere() {
    let (b, rx) = spawn(broken());
    let d = tempfile::tempdir().unwrap();
    let folder = d.path().join("game/assets/thing/materials");
    let rx2 = b.export_with_reply(ExportJob { graph: starter_graph(), name: "thing".into(), target: ExportTarget::Langsommar { folder: folder.clone() } });
    let r = rx2.recv_timeout(Duration::from_secs(60)).unwrap().unwrap();
    assert!(matches!(r, ExportReport::Langsommar(_)));
    wait(&rx, "exported", |e| matches!(e, UiEvent::Exported { textures: 4, .. }));
    for m in ["albedo", "normal", "roughness", "ao"] {
        assert!(folder.join(format!("thing_{m}.png")).is_file(), "{m}");
    }
    assert!(!folder.join("thing.tres").exists(), "no Godot resource in a game set");
}

#[test]
fn evaluation_queued_before_an_export_is_not_lost() {
    let (b, rx) = spawn(broken());
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("project.godot"), "config_version=5\n").unwrap();
    let job = || ExportJob { graph: starter_graph(), name: "x".into(), target: godot(d.path(), "") };
    // Send both before the worker can pick up either.
    for _ in 0..5 {
        b.evaluate(starter_graph(), None);
        b.export(job());
    }
    let (mut exports, mut evaluated) = (0, false);
    wait(&rx, "export and evaluation", |e| {
        match e {
            UiEvent::Exported { .. } => exports += 1,
            UiEvent::Evaluated { .. } => evaluated = true,
            _ => {}
        }
        exports == 5 && evaluated
    });
}

#[test]
fn disconnecting_an_output_clears_its_images() {
    let (b, rx) = spawn(broken());
    let mut g = Graph { resolution: 64, ..Graph::default() };
    let s = g.add_node("perlin", [0.0, 0.0]).unwrap();
    let o = g.add_node("output", [0.0, 0.0]).unwrap();
    g.connect(s, o, "input").unwrap();
    b.evaluate(g.clone(), Some(o));
    wait(&rx, "first evaluation", |e| matches!(e, UiEvent::Evaluated { .. }));
    g.disconnect(o, "input");
    b.evaluate(g, Some(o));
    let thumb = format!("thumb/{}", o.0);
    let (mut thumb_cleared, mut view_cleared) = (false, false);
    wait(&rx, "cleared images", |e| {
        if let UiEvent::Image { key, width: 1, .. } = e {
            thumb_cleared |= *key == thumb;
            view_cleared |= key == "view";
        }
        matches!(e, UiEvent::Evaluated { .. })
    });
    assert!(thumb_cleared && view_cleared, "thumb {thumb_cleared}, view {view_cleared}");
}

#[test]
fn dropping_the_backend_releases_the_preview() {
    let (f, _, _) = fake();
    let (b, rx) = spawn(f.clone());
    b.evaluate(starter_graph(), None);
    wait(&rx, "first preview frame", |e| matches!(e, UiEvent::Image { key, .. } if key == "preview"));
    // The factory's Arc is shared with the preview thread while it runs; dropping the backend
    // joins that thread, so only ours is left.
    assert!(Arc::strong_count(&f) >= 2);
    drop(b);
    assert_eq!(Arc::strong_count(&f), 1, "the preview thread outlived the backend");
}

/// A material that is one flat color.
fn flat(color: [f32; 4]) -> (Graph, ms_graph::NodeId) {
    let mut g = Graph { resolution: 64, ..Graph::default() };
    let c = g.add_node("uniform_color", [0.0, 0.0]).unwrap();
    g.node_mut(c).unwrap().params.insert("color".into(), ms_graph::ParamValue::Color(color));
    let out = g.add_node("output", [200.0, 0.0]).unwrap();
    g.connect(c, out, "input").unwrap();
    (g, c)
}

#[test]
fn read_image_returns_a_node_at_the_requested_size() {
    let (b, _rx) = spawn(broken());
    let (g, c) = flat([1.0, 0.0, 0.0, 1.0]);
    let img = b.read_image(g.clone(), c, 16).recv_timeout(Duration::from_secs(60)).unwrap().unwrap();
    assert_eq!((img.width, img.height), (16, 16));
    assert_eq!(&img.rgba[..4], &[255, 0, 0, 255]);
    let e = b.read_image(g, ms_graph::NodeId(99), 16).recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(e.is_err());
}

#[test]
fn capture_without_a_preview_fails_quickly() {
    let (b, _rx) = spawn(broken());
    let e = b.capture_preview().recv_timeout(Duration::from_secs(30)).unwrap().unwrap_err();
    assert!(e.contains("not running"), "{e}");
    b.settled().recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
}

#[test]
fn capture_shows_the_material_evaluated_just_before_it() {
    let (f, _, _) = fake();
    let (b, _rx) = spawn(f);
    b.set_environment("neutral".into());
    b.resize_preview(64, 64);
    let center = |f: &Frame| {
        let i = ((f.height / 2 * f.width + f.width / 2) * 4) as usize;
        [f.rgba[i] as i32, f.rgba[i + 1] as i32, f.rgba[i + 2] as i32]
    };
    for (color, red) in [([0.9, 0.1, 0.1, 1.0], true), ([0.1, 0.1, 0.9, 1.0], false), ([0.9, 0.1, 0.1, 1.0], true)] {
        // No waiting between the two: the capture must still show this material.
        b.evaluate(flat(color).0, None);
        let f = b.capture_preview().recv_timeout(Duration::from_secs(90)).unwrap().unwrap();
        let [r, _, bl] = center(&f);
        assert_eq!(r > bl + 30, red, "center {:?}", center(&f));
        assert_eq!(bl > r + 30, !red, "center {:?}", center(&f));
    }
}
