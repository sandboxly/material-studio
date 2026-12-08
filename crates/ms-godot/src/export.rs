use crate::material::{collect_maps, material_spec, Map, ScalarValue};
use crate::GodotError;
use ms_engine::Engine;
use ms_graph::{Channel, Graph};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

pub struct ExportRequest<'a> {
    /// Folder containing `project.godot`.
    pub project: &'a Path,
    /// Folder inside the project, e.g. `materials/rock`.
    pub subfolder: &'a str,
    pub name: &'a str,
}

#[derive(Debug)]
pub struct ExportReport {
    pub material: PathBuf,
    pub textures: Vec<PathBuf>,
    /// The `res://` path of the material.
    pub res_path: String,
}

/// Paths the export would write. Lets the UI warn before overwriting.
pub fn material_path(req: &ExportRequest) -> PathBuf {
    req.project.join(req.subfolder).join(format!("{}.tres", req.name))
}

fn check_request(req: &ExportRequest) -> Result<(), GodotError> {
    if !req.project.join("project.godot").is_file() {
        return Err(GodotError::NotAProject(req.project.display().to_string()));
    }
    let valid = !req.name.is_empty()
        && req.name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if !valid {
        return Err(GodotError::BadName(req.name.into()));
    }
    let sub = Path::new(req.subfolder);
    let inside = sub.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside || req.subfolder.contains('\\') || req.subfolder.contains('"') {
        return Err(GodotError::BadSubfolder(req.subfolder.into()));
    }
    Ok(())
}

fn res_path(subfolder: &str, file: &str) -> String {
    let clean: Vec<String> = Path::new(subfolder)
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if clean.is_empty() {
        format!("res://{file}")
    } else {
        format!("res://{}/{file}", clean.join("/"))
    }
}

/// Writes PNG textures and a `.tres` `StandardMaterial3D` into a Godot project. Writes go
/// through a temp file and rename, so a running Godot editor never imports a partial file.
pub fn export_material(engine: &Engine, g: &Graph, req: &ExportRequest) -> Result<ExportReport, GodotError> {
    check_request(req)?;
    let (maps, has_opacity) = collect_maps(engine, g)?;
    if maps.is_empty() {
        return Err(GodotError::NothingToExport);
    }
    let dir = req.project.join(req.subfolder);
    std::fs::create_dir_all(&dir)?;
    let mut textures = Vec::new();
    let mut files = Vec::new();
    for m in &maps {
        let file = format!("{}_{}.png", req.name, m.channel.id());
        let path = dir.join(&file);
        write_atomic(&path, &encode_png(m, has_opacity)?)?;
        textures.push(path);
        files.push((m.channel, res_path(req.subfolder, &file)));
    }
    let channels: Vec<Channel> = maps.iter().map(|m| m.channel).collect();
    let tres = render_tres(&channels, has_opacity, &files);
    let material = material_path(req);
    write_atomic(&material, tres.as_bytes())?;
    Ok(ExportReport {
        material,
        textures,
        res_path: res_path(req.subfolder, &format!("{}.tres", req.name)),
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Grayscale channels are written as 1-channel PNGs, which are smaller and read correctly
/// through Godot's default red texture channel. Everything exports at 8 bits per channel.
fn encode_png(m: &Map, has_opacity: bool) -> Result<Vec<u8>, GodotError> {
    let is_color = m.channel.is_color();
    let keep_alpha = m.channel == Channel::BaseColor && has_opacity;
    let (color, data): (png::ColorType, Vec<u8>) = if keep_alpha {
        (png::ColorType::Rgba, m.image.rgba.clone())
    } else if is_color {
        (png::ColorType::Rgb, m.image.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect())
    } else {
        (png::ColorType::Grayscale, m.image.rgba.chunks_exact(4).map(|p| p[0]).collect())
    };
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, m.image.width, m.image.height);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    let e = |e: png::EncodingError| GodotError::Png(e.to_string());
    let mut w = enc.write_header().map_err(e)?;
    w.write_image_data(&data).map_err(e)?;
    w.finish().map_err(e)?;
    Ok(out)
}

/// Renders the Godot text resource. `files` maps channels to `res://` paths.
pub fn render_tres(channels: &[Channel], has_opacity: bool, files: &[(Channel, String)]) -> String {
    let spec = material_spec(channels, has_opacity);
    let mut files_used: Vec<Channel> = spec.textures.values().copied().collect();
    files_used.sort_by_key(|c| *c as usize);
    files_used.dedup();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "[gd_resource type=\"StandardMaterial3D\" load_steps={} format=3]\n",
        files_used.len() + 1
    );
    // One resource per file: a channel may fill several slots (subsurface fills two).
    let mut ids: Vec<(&str, String)> = Vec::new();
    let mut loaded: Vec<(Channel, String)> = Vec::new();
    for (prop, channel) in &spec.textures {
        let id = match loaded.iter().find(|(c, _)| c == channel) {
            Some((_, id)) => id.clone(),
            None => {
                let path = &files.iter().find(|(c, _)| c == channel).expect("every texture has a file").1;
                let id = format!("{}_{}", loaded.len() + 1, channel.id());
                let _ = writeln!(out, "[ext_resource type=\"Texture2D\" path=\"{path}\" id=\"{id}\"]");
                loaded.push((*channel, id.clone()));
                id
            }
        };
        ids.push((*prop, id));
    }
    out.push_str("\n[resource]\n");
    for (prop, value) in &spec.values {
        let _ = match value {
            ScalarValue::Float(v) => writeln!(out, "{prop} = {v:?}"),
            ScalarValue::Int(v) => writeln!(out, "{prop} = {v}"),
            ScalarValue::Bool(v) => writeln!(out, "{prop} = {v}"),
            ScalarValue::Color(c) => writeln!(out, "{prop} = Color({:?}, {:?}, {:?}, {:?})", c[0], c[1], c[2], c[3]),
        };
    }
    for (prop, id) in ids {
        let _ = writeln!(out, "{prop} = ExtResource(\"{id}\")");
    }
    out
}
