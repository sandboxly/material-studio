//! Writes a graph's maps as PNGs without the app or Godot, for scripted pipelines
//! (2026-12-02, the stone tools': tileable surfaces baked to files that a second graph reads
//! back through Image Input nodes):
//!
//!   cargo run --release -p ms-export --example bake -- <graph.msgraph> <out-dir> <prefix> [--16]
//!
//! Writes `<prefix>_<channel>.png` for every material output (albedo, normal, roughness, ...):
//! the colour channels (base colour, normal, emission, subsurface: `Channel::is_color`) as 8-bit
//! RGB, the rest as gray. `--16` writes the gray maps
//! at 16 bits, for a height that a later graph turns into a normal (8 bits terrace it).
//! The graph's Image Input paths are read from the graph file's folder.
use ms_engine::Engine;
use ms_graph::{Channel, Graph};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(graph_path), Some(out), Some(prefix)) = (args.get(1), args.get(2), args.get(3)) else {
        eprintln!("usage: bake <graph.msgraph> <out-dir> <prefix> [--16]");
        std::process::exit(2);
    };
    let wide = args.iter().any(|a| a == "--16");
    let out = Path::new(out);
    std::fs::create_dir_all(out).unwrap();
    let mut graph = Graph::from_json(&std::fs::read_to_string(graph_path).unwrap()).unwrap_or_else(|e| {
        eprintln!("{graph_path}: {e}");
        std::process::exit(1);
    });
    graph.base_dir = Path::new(graph_path).parent().map(|p| p.to_path_buf());
    let mut engine = Engine::new().unwrap();
    let t = std::time::Instant::now();
    if let Err(e) = engine.evaluate(&graph) {
        eprintln!("{graph_path}: {e}");
        std::process::exit(1);
    }
    for c in Channel::ALL {
        let Some(node) = graph.output_for(c) else { continue };
        if graph.input_of(node.id, "input").is_none() {
            continue;
        }
        let img = engine.read(node.id).unwrap();
        let colour = c.is_color();
        let path = out.join(format!("{prefix}_{}.png", c.id()));
        let file = std::fs::File::create(&path).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width, img.height);
        let q8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let data: Vec<u8> = if colour {
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            img.rgba.iter().flat_map(|p| [q8(p[0]), q8(p[1]), q8(p[2])]).collect()
        } else if wide {
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::Sixteen);
            img.rgba.iter().flat_map(|p| ((p[0].clamp(0.0, 1.0) * 65535.0 + 0.5) as u16).to_be_bytes()).collect()
        } else {
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::Eight);
            img.rgba.iter().map(|p| q8(p[0])).collect()
        };
        enc.write_header().unwrap().write_image_data(&data).unwrap();
        println!("wrote {}", path.display());
    }
    println!("baked {} nodes at {}px in {:.2}s", graph.nodes.len(), graph.resolution, t.elapsed().as_secs_f32());
}
