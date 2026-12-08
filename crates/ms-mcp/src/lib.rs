//! Lets an agent such as Claude Code drive Material Studio through the Model Context Protocol.
//!
//! Claude Code starts `material-studio --mcp`, which runs [`bridge::run`]: a stdio MCP server
//! that answers protocol requests itself and forwards tool calls over a token-protected
//! localhost socket ([`link`]) to the running app, starting the app if needed. The app runs
//! each tool on its UI thread, so every change appears on screen and can be undone.
pub mod bridge;
pub mod image;
pub mod link;
pub mod ops;
pub mod tools;

pub use tools::{Content, Step, ToolResult};
