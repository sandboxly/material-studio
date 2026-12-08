//! Godot integration: finding the engine, exporting materials, and the live preview.
pub mod export;
pub mod locate;
pub mod material;
pub mod preview;

pub use export::{export_material, ExportReport, ExportRequest};
pub use locate::{find_godot, godot_version};
pub use material::{collect_maps, material_spec, Map, MaterialSpec, ScalarValue};
pub use preview::{Frame, Preview, PreviewEvent, PreviewInfo, Renderer};

#[derive(Debug, thiserror::Error)]
pub enum GodotError {
    #[error("Godot was not found. Install Godot 4 or set its path in Settings (MS_GODOT also works).")]
    NotFound,
    #[error("`{0}` is not a usable Godot 4 executable: {1}")]
    BadExecutable(String, String),
    #[error("`{0}` is not a Godot project (it has no project.godot)")]
    NotAProject(String),
    #[error("invalid export path `{0}`: it must be a relative folder inside the project")]
    BadSubfolder(String),
    #[error("invalid material name `{0}`: use letters, digits, `_` and `-`")]
    BadName(String),
    #[error("the graph has no connected Material Output nodes, so there is nothing to export")]
    NothingToExport,
    #[error("preview failed: {0}")]
    Preview(String),
    #[error(transparent)]
    Engine(#[from] ms_engine::EngineError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("PNG encoding failed: {0}")]
    Png(String),
}
