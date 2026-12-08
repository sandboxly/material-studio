//! The 3D preview, as the rest of Material Studio sees it: a small interface (`PreviewRenderer`)
//! that a renderer stands behind. The app depends on this interface, never on a renderer, so
//! the one behind it can be swapped (and faked in tests).
//!
//! Since 2026-12-08 the renderer is Langsommar's own (`langsommar.rs`, the game's `ls_render`
//! crate, in this process on its own wgpu device): a material looks here as it will in the game.
//! It replaced a hidden Godot process driven over a socket.
use ms_engine::Map;
use ms_graph::Channel;

#[cfg(feature = "langsommar")]
pub mod langsommar;

/// A drawn frame: RGBA8, display-encoded, rows packed.
#[derive(Clone, Debug)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What renders, for the status line.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewInfo {
    /// e.g. "Langsommar".
    pub renderer: String,
    /// The GPU and its API.
    pub adapter: String,
    /// Channels the renderer does not show (the game does not wear them on a prop), so the
    /// person is told rather than left wondering why a map changes nothing.
    pub unseen: Vec<Channel>,
}

/// A live material preview. Every setter only records; `frame` draws.
pub trait PreviewRenderer {
    fn info(&self) -> PreviewInfo;
    /// The material's maps (opacity, if any, in the base colour's alpha: `has_opacity`).
    fn set_material(&mut self, maps: &[Map], has_opacity: bool) -> Result<(), String>;
    /// One of `MESHES`; anything else is the sphere.
    fn set_mesh(&mut self, name: &str);
    /// One of `ENVIRONMENTS`; anything else is the studio.
    fn set_environment(&mut self, name: &str);
    /// The orbit about the mesh: yaw (radians), pitch (radians, negative looks down), distance.
    fn set_camera(&mut self, yaw: f32, pitch: f32, distance: f32);
    /// Texture repeats across the mesh.
    fn set_uv_scale(&mut self, scale: f32);
    /// The frame's size in pixels.
    fn resize(&mut self, width: u32, height: u32);
    /// Draws the next frame while the view is still settling after a change (the temporal
    /// antialiasing converges over several frames); None once it has settled.
    fn frame(&mut self) -> Result<Option<Frame>, String>;
}

/// Makes a renderer, on the thread that will own it (a GPU device and its textures stay on one
/// thread). Called again to restart the preview.
pub type Factory = std::sync::Arc<dyn Fn() -> Result<Box<dyn PreviewRenderer>, String> + Send + Sync>;

pub const MESHES: [&str; 5] = ["sphere", "cube", "plane", "cylinder", "torus"];
/// "backlit" keeps the sun behind the mesh as seen from the camera: it shows the Subsurface
/// channel, light passing through thin parts.
pub const ENVIRONMENTS: [&str; 5] = ["studio", "outdoor", "sunset", "neutral", "backlit"];

/// The renderer this build ships: Langsommar's, when built with it.
pub fn default_factory() -> Factory {
    #[cfg(feature = "langsommar")]
    {
        std::sync::Arc::new(|| langsommar::LangsommarPreview::new().map(|p| Box::new(p) as Box<dyn PreviewRenderer>))
    }
    #[cfg(not(feature = "langsommar"))]
    {
        std::sync::Arc::new(|| Err("This build has no 3D preview renderer (built without the `langsommar` feature).".into()))
    }
}
