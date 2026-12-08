use ms_engine::Engine;
use ms_godot::export::{material_path, render_tres};
use ms_godot::*;
use ms_graph::*;
use std::path::Path;
use std::process::Command;

fn sample_graph(channels: &[(i32, &str)]) -> Graph {
    let mut g = Graph { resolution: 64, ..Graph::default() };
    for (channel, source) in channels {
        let s = g.add_node(source, [0.0, 0.0]).unwrap();
        let o = g.add_node("output", [0.0, 0.0]).unwrap();
        g.node_mut(o).unwrap().params.insert("channel".into(), ParamValue::Int(*channel));
        g.connect(s, o, "input").unwrap();
    }
    g
}

fn project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("project.godot"), "config_version=5\n").unwrap();
    d
}

fn export(g: &Graph, dir: &Path, sub: &str, name: &str) -> Result<ExportReport, ms_godot::GodotError> {
    let mut e = Engine::new().unwrap();
    e.evaluate(g).unwrap();
    export_material(&e, g, &ExportRequest { project: dir, subfolder: sub, name })
}

#[test]
fn refuses_paths_outside_the_project_and_unsafe_names() {
    let d = project();
    let g = sample_graph(&[(0, "perlin")]);
    for sub in ["../evil", "/etc", "a/../../b", "a\\b", "a\"b"] {
        assert!(matches!(export(&g, d.path(), sub, "m"), Err(GodotError::BadSubfolder(_))), "{sub}");
    }
    for name in ["", "a/b", "../x", "a b", "a\"b"] {
        assert!(matches!(export(&g, d.path(), "", name), Err(GodotError::BadName(_))), "{name:?}");
    }
    assert!(!d.path().parent().unwrap().join("evil").exists());
}

#[test]
fn refuses_non_projects_and_empty_graphs() {
    let d = tempfile::tempdir().unwrap();
    let g = sample_graph(&[(0, "perlin")]);
    assert!(matches!(export(&g, d.path(), "", "m"), Err(GodotError::NotAProject(_))));
    let p = project();
    assert!(matches!(export(&sample_graph(&[]), p.path(), "", "m"), Err(GodotError::NothingToExport)));
    // An output with nothing wired in contributes no texture either.
    let mut g = Graph { resolution: 64, ..Graph::default() };
    g.add_node("output", [0.0, 0.0]).unwrap();
    assert!(matches!(export(&g, p.path(), "", "m"), Err(GodotError::NothingToExport)));
}

#[test]
fn tres_enables_the_properties_each_texture_needs() {
    let files: Vec<_> = Channel::ALL.iter().map(|c| (*c, format!("res://{}.png", c.id()))).collect();
    let t = render_tres(&[Channel::Metallic, Channel::Emission, Channel::Normal], false, &files);
    assert!(t.starts_with("[gd_resource type=\"StandardMaterial3D\" load_steps=4 format=3]"), "{t}");
    for want in [
        "metallic = 1.0", "normal_enabled = true", "emission_enabled = true",
        "emission = Color(1.0, 1.0, 1.0, 1.0)", "path=\"res://normal.png\"",
    ] {
        assert!(t.contains(want), "missing {want}\n{t}");
    }
    assert!(!t.contains("transparency"));
}

#[test]
fn subsurface_fills_both_godot_slots_from_one_file() {
    let files: Vec<_> = Channel::ALL.iter().map(|c| (*c, format!("res://{}.png", c.id()))).collect();
    let t = render_tres(&[Channel::BaseColor, Channel::Subsurface], false, &files);
    // Two files (albedo, subsurface) plus the material itself.
    assert!(t.starts_with("[gd_resource type=\"StandardMaterial3D\" load_steps=3 format=3]"), "{t}");
    assert_eq!(t.matches("path=\"res://subsurface.png\"").count(), 1, "one resource per file\n{t}");
    for want in [
        "subsurf_scatter_enabled = true", "subsurf_scatter_strength = 1.0",
        "subsurf_scatter_transmittance_enabled = true",
        "subsurf_scatter_transmittance_color = Color(1.0, 1.0, 1.0, 1.0)",
        "subsurf_scatter_transmittance_depth = 0.25", "subsurf_scatter_transmittance_boost = 0.0",
        "subsurf_scatter_texture = ExtResource(\"2_subsurface\")",
        "subsurf_scatter_transmittance_texture = ExtResource(\"2_subsurface\")",
    ] {
        assert!(t.contains(want), "missing {want}\n{t}");
    }
    // Unconnected: not a single subsurface key, so older materials are exactly as they were.
    let plain = render_tres(&[Channel::BaseColor], false, &files);
    assert!(!plain.contains("subsurf"), "{plain}");
    assert!(material_spec(&[Channel::BaseColor, Channel::Roughness], false).values.keys().all(|k| !k.contains("subsurf")));
}

#[test]
fn subsurface_exports_as_an_rgb_png_beside_the_others() {
    let d = project();
    let mut g = sample_graph(&[(0, "perlin")]);
    let c = g.add_node("uniform_color", [0.0, 0.0]).unwrap();
    g.node_mut(c).unwrap().params.insert("color".into(), ParamValue::Color([1.0, 0.5, 0.25, 1.0]));
    let o = g.add_node("output", [0.0, 0.0]).unwrap();
    g.node_mut(o).unwrap().params.insert("channel".into(), ParamValue::Int(8));
    g.connect(c, o, "input").unwrap();
    let r = export(&g, d.path(), "", "candle_wax").unwrap();
    let names: Vec<String> = r.textures.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["candle_wax_albedo.png", "candle_wax_subsurface.png"]);
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&r.textures[1]).unwrap()));
    let mut rd = dec.read_info().unwrap();
    let mut buf = vec![0; rd.output_buffer_size().unwrap()];
    let info = rd.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb, "the hue must survive");
    assert_eq!(&buf[..3], &[255, 128, 64]);
    let tres = std::fs::read_to_string(&r.material).unwrap();
    assert!(tres.contains("path=\"res://candle_wax_subsurface.png\""), "{tres}");
}

#[test]
fn opacity_goes_into_base_color_alpha() {
    let d = project();
    let mut g = sample_graph(&[(0, "uniform_color")]);
    let gray = g.add_node("uniform_gray", [0.0, 0.0]).unwrap();
    g.node_mut(gray).unwrap().params.insert("value".into(), ParamValue::Float(0.25));
    let o = g.add_node("output", [0.0, 0.0]).unwrap();
    g.node_mut(o).unwrap().params.insert("channel".into(), ParamValue::Int(7));
    g.connect(gray, o, "input").unwrap();
    let r = export(&g, d.path(), "", "glass").unwrap();
    assert_eq!(r.textures.len(), 1, "opacity must not get its own file");
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&r.textures[0]).unwrap()));
    let mut rd = dec.read_info().unwrap();
    let mut buf = vec![0; rd.output_buffer_size().unwrap()];
    let info = rd.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    assert_eq!(buf[3], 64);
    assert!(std::fs::read_to_string(&r.material).unwrap().contains("transparency = 1"));
}

#[test]
fn reexport_overwrites_cleanly_and_leaves_no_temp_files() {
    let d = project();
    let g = sample_graph(&[(0, "perlin"), (2, "voronoi")]);
    export(&g, d.path(), "mats/rock", "rock").unwrap();
    let r = export(&g, d.path(), "mats/rock", "rock").unwrap();
    assert_eq!(r.res_path, "res://mats/rock/rock.tres");
    assert!(material_path(&ExportRequest { project: d.path(), subfolder: "mats/rock", name: "rock" }).is_file());
    let names: Vec<String> = std::fs::read_dir(d.path().join("mats/rock")).unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(names.iter().all(|n| !n.ends_with(".tmp")));
}

/// The real check: Godot itself must import the export and load it as a working material.
#[test]
fn godot_imports_and_loads_the_exported_material() {
    let Ok(godot) = find_godot(None) else {
        panic!("this test needs Godot 4. Install it or set MS_GODOT.");
    };
    let d = project();
    let g = sample_graph(&[
        (0, "uniform_color"), (1, "normal_from_height"), (2, "perlin"), (3, "voronoi"),
        (4, "ao_from_height"), (5, "bricks"), (6, "uniform_color"), (7, "uniform_gray"),
        (8, "uniform_color"),
    ]);
    let r = export(&g, d.path(), "materials/test", "all_maps").unwrap();
    let res = r.res_path.clone();

    let imp = Command::new(&godot)
        .args(["--headless", "--import", "--path"])
        .arg(d.path())
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&imp.stdout).to_string() + &String::from_utf8_lossy(&imp.stderr);
    assert!(imp.status.success(), "import failed:\n{log}");

    let check = format!(r#"extends SceneTree
func _initialize():
	var m = load("{res}")
	assert(m is StandardMaterial3D)
	var ok = m.albedo_texture is Texture2D and m.normal_texture is Texture2D \
		and m.roughness_texture is Texture2D and m.metallic_texture is Texture2D \
		and m.ao_texture is Texture2D and m.heightmap_texture is Texture2D \
		and m.emission_texture is Texture2D \
		and m.subsurf_scatter_texture is Texture2D and m.subsurf_scatter_transmittance_texture is Texture2D \
		and m.subsurf_scatter_texture == m.subsurf_scatter_transmittance_texture \
		and m.subsurf_scatter_enabled and m.subsurf_scatter_transmittance_enabled \
		and m.normal_enabled and m.ao_enabled and m.heightmap_enabled and m.emission_enabled \
		and m.metallic == 1.0 and m.transparency == BaseMaterial3D.TRANSPARENCY_ALPHA \
		and m.albedo_texture.get_width() == 64
	print("MATERIAL_CHECK=", ok)
	quit()
"#);
    std::fs::write(d.path().join("check.gd"), check).unwrap();
    let run = Command::new(&godot)
        .args(["--headless", "--path"])
        .arg(d.path())
        .args(["--script", "check.gd"])
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&run.stdout).to_string() + &String::from_utf8_lossy(&run.stderr);
    assert!(log.contains("MATERIAL_CHECK=true"), "Godot rejected the material:\n{log}");
    assert!(!log.contains("ERROR"), "Godot logged errors:\n{log}");
}
