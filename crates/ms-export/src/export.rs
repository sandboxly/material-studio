//! The Godot export: a StandardMaterial3D `.tres` and its PNGs, written into a Godot project.
//! Plain file writing; nothing here runs Godot.
use crate::material::{material_spec, ScalarValue};
use crate::png_out::{encode_png, write_atomic};
use crate::{valid_name, ExportError};
use ms_engine::{collect_maps, Engine};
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

fn check_request(req: &ExportRequest) -> Result<(), ExportError> {
    if !req.project.join("project.godot").is_file() {
        return Err(ExportError::NotAProject(req.project.display().to_string()));
    }
    if !valid_name(req.name) {
        return Err(ExportError::BadName(req.name.into()));
    }
    let sub = Path::new(req.subfolder);
    let inside = sub.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !inside || req.subfolder.contains('\\') || req.subfolder.contains('"') {
        return Err(ExportError::BadSubfolder(req.subfolder.into()));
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
pub fn export_material(engine: &Engine, g: &Graph, req: &ExportRequest) -> Result<ExportReport, ExportError> {
    check_request(req)?;
    let (maps, has_opacity) = collect_maps(engine, g)?;
    if maps.is_empty() {
        return Err(ExportError::NothingToExport);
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
