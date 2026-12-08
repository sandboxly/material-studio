//! Renders a graph without the app: every map as a PNG, plus real Godot renders.
//!
//!   cargo run -p ms-godot --example render -- <graph.msgraph> <out-dir> [--all-renderers | --maps-only]
//!
//! For judging a material by eye while developing it. Needs Godot 4 and a display.
use ms_engine::Engine;
use ms_godot::*;
use ms_graph::Graph;
use std::path::Path;
use std::time::{Duration, Instant};

/// Mesh, environment, yaw, pitch, distance, UV scale.
const SHOTS: &[(&str, &str, f32, f32, f32, f32)] = &[
    ("plane", "studio", 0.0, -0.25, 1.9, 1.0),
    ("plane", "outdoor", 0.35, -0.55, 2.2, 1.0), // grazing light, shows relief and sheen
    ("plane", "neutral", 0.0, 0.0, 0.7, 1.0),    // close-up of a quarter of the tile
    ("cube", "studio", 0.6, -0.4, 2.6, 1.0),
    ("sphere", "sunset", 0.6, -0.3, 1.7, 1.0),
    ("sphere", "backlit", 0.6, -0.15, 1.7, 1.0), // light through thin parts (Subsurface)
];

fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    let file = std::fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}

/// The last frame drawn for `generation`, once Godot has gone idle.
fn settled(p: &Preview, generation: u32) -> Frame {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut last: Option<Frame> = None;
    let mut quiet_since = Instant::now();
    while Instant::now() < deadline {
        match p.events().recv_timeout(Duration::from_millis(50)) {
            Ok(PreviewEvent::Frame(f)) if f.generation >= generation => {
                last = Some(f);
                quiet_since = Instant::now();
            }
            Ok(PreviewEvent::Exited(r)) => panic!("Godot exited: {r}"),
            _ => {}
        }
        if last.is_some() && quiet_since.elapsed() > Duration::from_millis(600) {
            break;
        }
    }
    last.expect("no frame from Godot")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(graph_path), Some(out)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: render <graph.msgraph> <out-dir> [--all-renderers | --maps-only]");
        std::process::exit(2);
    };
    let out = Path::new(out);
    std::fs::create_dir_all(out).unwrap();
    let mut graph = Graph::from_json(&std::fs::read_to_string(graph_path).unwrap()).unwrap();
    graph.base_dir = Path::new(graph_path).parent().map(|p| p.to_path_buf());

    let mut engine = Engine::new().unwrap();
    let t = Instant::now();
    engine.evaluate(&graph).unwrap();
    println!("evaluated {} nodes at {}px in {:.2}s", graph.nodes.len(), graph.resolution, t.elapsed().as_secs_f32());
    let (maps, has_opacity) = collect_maps(&engine, &graph).unwrap();
    for m in &maps {
        save_png(&out.join(format!("map_{}.png", m.channel.id())), m.image.width, m.image.height, &m.image.rgba);
    }

    if args.iter().any(|a| a == "--maps-only") {
        return;
    }
    let renderers: &[Renderer] =
        if args.iter().any(|a| a == "--all-renderers") { &Renderer::ALL } else { &[Renderer::ForwardPlus] };
    let godot = find_godot(None).unwrap();
    for &r in renderers {
        let mut p = Preview::start(&godot, r).unwrap();
        p.resize(900, 900).unwrap();
        for (i, (mesh, env, yaw, pitch, dist, uv)) in SHOTS.iter().enumerate() {
            p.set_mesh(mesh).unwrap();
            p.set_environment(env).unwrap();
            p.set_camera(*yaw, *pitch, *dist).unwrap();
            p.set_uv_scale(*uv).unwrap();
            // A fresh generation, so the settled frame is known to include all of the above.
            let g = p.set_material(&maps, has_opacity).unwrap();
            let f = settled(&p, g);
            let name = format!("{}_{i}_{mesh}_{env}.png", r.method());
            save_png(&out.join(&name), f.width, f.height, &f.rgba);
        }
        println!("{}: {} shots", r.label(), SHOTS.len());
    }
    println!("wrote {}", out.display());
}
