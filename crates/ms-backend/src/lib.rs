//! Application logic with no Qt dependency: worker threads, the preview's lifecycle, settings and
//! the JSON the UI reads. The Qt layer forwards calls here and displays `UiEvent`s.
pub mod catalogue;
pub mod sample;
pub mod settings;
pub mod worker;

pub use settings::Settings;
pub use worker::{Backend, ExportJob, ExportReport, ExportTarget, UiEvent};
