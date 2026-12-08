use ms_backend::sample::starter_graph;
use ms_backend::worker::{ExportJob, PreviewStatus};
use ms_backend::*;
use ms_godot::Renderer;
use ms_graph::Graph;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn spawn(renderer: Renderer, godot: Option<std::path::PathBuf>) -> (Backend, Receiver<UiEvent>) {
    let (tx, rx) = channel();
    let tx = std::sync::Mutex::new(tx);
    let b = Backend::spawn(renderer, godot, Arc::new(move |e| {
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
fn starter_graph_reaches_the_preview_on_every_renderer_switch() {
    let (b, rx) = spawn(Renderer::Compatibility, None);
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

    for r in [Renderer::Compatibility, Renderer::Mobile, Renderer::ForwardPlus] {
        b.set_renderer(r);
        // Skipping the first state: setting the current renderer again is a no-op.
        if r != Renderer::Compatibility {
            wait(&rx, "renderer change", |e| matches!(e, UiEvent::Preview(PreviewStatus::Running { method, .. }) if method == r.method()));
        }
        wait(&rx, "frame", |e| matches!(e, UiEvent::Image { key, .. } if key == "preview"));
    }
}

#[test]
fn missing_godot_reports_stopped_and_evaluation_still_works() {
    let (b, rx) = spawn(Renderer::Compatibility, Some("/nonexistent/godot".into()));
    let mut stopped = false;
    let g = starter_graph();
    b.evaluate(g, None);
    wait(&rx, "evaluation without Godot", |e| {
        if matches!(e, UiEvent::Preview(PreviewStatus::Stopped(_))) { stopped = true; }
        matches!(e, UiEvent::Evaluated { .. })
    });
    if !stopped {
        wait(&rx, "stopped status", |e| matches!(e, UiEvent::Preview(PreviewStatus::Stopped(_))));
    }
}

#[test]
fn export_job_writes_into_project_and_errors_are_reported() {
    let (b, rx) = spawn(Renderer::Compatibility, Some("/nonexistent/godot".into()));
    let d = tempfile::tempdir().unwrap();
    b.export(ExportJob { graph: starter_graph(), project: d.path().into(), subfolder: "m".into(), name: "x".into() });
    wait(&rx, "not-a-project error", |e| matches!(e, UiEvent::Error(m) if m.contains("project.godot")));
    std::fs::write(d.path().join("project.godot"), "config_version=5\n").unwrap();
    let mut res = String::new();
    b.export(ExportJob { graph: starter_graph(), project: d.path().into(), subfolder: "m".into(), name: "x".into() });
    wait(&rx, "export", |e| {
        if let UiEvent::Exported { res_path, textures } = e {
            assert_eq!(*textures, 4);
            res = res_path.clone();
            return true;
        }
        false
    });
    assert_eq!(res, "res://m/x.tres");
    assert!(d.path().join("m/x_albedo.png").is_file());
}

#[test]
fn resolve_godot_path_handles_app_bundles() {
    let d = tempfile::tempdir().unwrap();
    let app = d.path().join("Godot.app");
    std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
    std::fs::write(app.join("Contents/MacOS/Godot"), "").unwrap();
    assert_eq!(settings::resolve_godot_path(app.clone()), app.join("Contents/MacOS/Godot"));
    let plain = d.path().join("godot");
    assert_eq!(settings::resolve_godot_path(plain.clone()), plain);
}

#[test]
fn evaluation_queued_before_an_export_is_not_lost() {
    let (b, rx) = spawn(Renderer::Compatibility, Some("/nonexistent/godot".into()));
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("project.godot"), "config_version=5\n").unwrap();
    let job = || ExportJob { graph: starter_graph(), project: d.path().into(), subfolder: String::new(), name: "x".into() };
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
    let (b, rx) = spawn(Renderer::Compatibility, Some("/nonexistent/godot".into()));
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
fn dropping_the_backend_stops_godot_and_removes_temp_files() {
    let temp_dirs = || -> usize {
        let prefix = format!("material-studio-{}-", std::process::id());
        std::fs::read_dir(std::env::temp_dir()).unwrap().flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix)).count()
    };
    let (b, rx) = spawn(Renderer::Compatibility, None);
    b.evaluate(starter_graph(), None);
    wait(&rx, "first preview frame", |e| matches!(e, UiEvent::Image { key, .. } if key == "preview"));
    assert!(temp_dirs() >= 1);
    let before = temp_dirs();
    drop(b);
    assert!(temp_dirs() < before, "temporary textures left behind");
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
    let (b, _rx) = spawn(Renderer::Compatibility, Some("/nonexistent/godot".into()));
    let (g, c) = flat([1.0, 0.0, 0.0, 1.0]);
    let img = b.read_image(g.clone(), c, 16).recv_timeout(Duration::from_secs(60)).unwrap().unwrap();
    assert_eq!((img.width, img.height), (16, 16));
    assert_eq!(&img.rgba[..4], &[255, 0, 0, 255]);
    let e = b.read_image(g, ms_graph::NodeId(99), 16).recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(e.is_err());
}

#[test]
fn capture_without_godot_fails_quickly() {
    let (b, _rx) = spawn(Renderer::Compatibility, Some("/nonexistent/godot".into()));
    let e = b.capture_preview().recv_timeout(Duration::from_secs(30)).unwrap().unwrap_err();
    assert!(e.contains("not running"), "{e}");
    b.settled().recv_timeout(Duration::from_secs(30)).unwrap().unwrap();
}

#[test]
fn capture_shows_the_material_evaluated_just_before_it() {
    let (b, _rx) = spawn(Renderer::ForwardPlus, None);
    b.set_environment("neutral".into());
    b.resize_preview(64, 64);
    let center = |f: &ms_godot::Frame| {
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
