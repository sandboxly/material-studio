//! Material graph data model. Contains no GPU or UI code so it can be tested on its own.
pub mod defs;
pub mod document;
pub mod graph;

pub use defs::{all_defs, def, Channel, ChannelInfo, NodeDef, ParamDef, ParamKind, PortDef, PortKind};
pub use document::Document;
pub use graph::{Edge, Graph, GraphError, GradientStop, Node, NodeId, ParamValue};
