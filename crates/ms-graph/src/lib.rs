//! Material graph data model. Contains no GPU or UI code so it can be tested on its own.
//!
//! Its `.msgraph` file is also read by Arbor Studio, which bakes a linked document's maps with
//! this crate and `ms-engine` (arbor-studio `src/msbake.rs`; Langsommar `docs/arbor-ms-interop.md`):
//! a change to the file format is a change to Arbor's materials too.
pub mod defs;
pub mod document;
pub mod graph;

pub use defs::{all_defs, def, Channel, ChannelInfo, NodeDef, ParamDef, ParamKind, PortDef, PortKind};
pub use document::Document;
pub use graph::{Edge, Graph, GraphError, GradientStop, Node, NodeId, ParamValue};
