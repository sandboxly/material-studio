//! Writing a material out: a Godot StandardMaterial3D `.tres` with its PNGs (plain file writing:
//! no Godot is needed), and Langsommar's map set (the PNGs the game's `msset.rs` reads).
pub mod export;
pub mod langsommar;
pub mod material;
mod png_out;

pub use export::{export_material, ExportReport, ExportRequest};
pub use langsommar::{export_langsommar, LangsommarReport, LangsommarRequest};
pub use material::{material_spec, MaterialSpec, ScalarValue};
pub use ms_engine::{collect_maps, Map};

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("`{0}` is not a Godot project (it has no project.godot)")]
    NotAProject(String),
    #[error("invalid export path `{0}`: it must be a relative folder inside the project")]
    BadSubfolder(String),
    #[error("invalid material name `{0}`: use letters, digits, `_` and `-`")]
    BadName(String),
    #[error("the graph has no connected Material Output nodes, so there is nothing to export")]
    NothingToExport,
    #[error(transparent)]
    Engine(#[from] ms_engine::EngineError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("PNG encoding failed: {0}")]
    Png(String),
}

/// Letters, digits, `_` and `-`: safe in every file system and in a `res://` path.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
