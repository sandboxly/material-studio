//! The preview drawn by Langsommar's own renderer (the game's `ls_render` crate, its
//! `matpreview`): the game's sky, sun, fog, shadows, GTAO, antialiasing and grade, and the props'
//! shading with the subsurface kind, at the game's default options. A material looks here as it
//! will on a prop in the game, because it is the same code drawing it.
//!
//! It runs in this process, on a wgpu device of its own (not the engine's: the graph's compute
//! never waits behind a preview frame, and the preview's device can be dropped and made again on
//! a restart without touching the graph's).
use crate::{Frame, PreviewInfo, PreviewRenderer};
use ls_render::matpreview::{MapImage, MaterialPreview, WORN};
use ms_engine::Map;
use ms_graph::Channel;

pub struct LangsommarPreview {
    preview: MaterialPreview,
    info: PreviewInfo,
}

impl LangsommarPreview {
    pub fn new() -> Result<LangsommarPreview, String> {
        // Gpu::new panics when no adapter answers; a missing GPU is a message, not a crash.
        let gpu = std::panic::catch_unwind(|| ls_render::gpu::Gpu::new(None).0).map_err(|_| "Langsommar's renderer found no GPU adapter.".to_string())?;
        let preview = MaterialPreview::new(gpu);
        let a = preview.adapter();
        let info = PreviewInfo {
            renderer: "Langsommar".into(),
            adapter: format!("{} ({:?})", a.name, a.backend),
            unseen: Channel::ALL.into_iter().filter(|c| !WORN.contains(&c.id())).collect(),
        };
        Ok(LangsommarPreview { preview, info })
    }
}

impl PreviewRenderer for LangsommarPreview {
    fn info(&self) -> PreviewInfo {
        self.info.clone()
    }

    fn set_material(&mut self, maps: &[Map], has_opacity: bool) -> Result<(), String> {
        let images: Vec<MapImage> = maps.iter().map(|m| MapImage { channel: m.channel.id(), width: m.image.width, height: m.image.height, rgba: &m.image.rgba }).collect();
        self.preview.set_material(&images, has_opacity)
    }

    fn set_mesh(&mut self, name: &str) {
        self.preview.set_mesh(name);
    }

    fn set_environment(&mut self, name: &str) {
        self.preview.set_environment(name);
    }

    fn set_camera(&mut self, yaw: f32, pitch: f32, distance: f32) {
        self.preview.set_camera(yaw, pitch, distance);
    }

    fn set_uv_scale(&mut self, scale: f32) {
        self.preview.set_uv_scale(scale);
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.preview.resize(width, height);
    }

    fn frame(&mut self) -> Result<Option<Frame>, String> {
        Ok(self.preview.frame()?.map(|(width, height, rgba)| Frame { width, height, rgba }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ms_engine::Image8;

    /// The names this crate offers are the renderer's, so the picker never offers one it ignores.
    #[test]
    fn the_meshes_and_environments_are_the_renderers() {
        assert_eq!(crate::MESHES, ls_render::matpreview::MESHES);
        assert_eq!(crate::ENVIRONMENTS, ls_render::matpreview::ENVIRONMENTS);
    }

    /// On the real GPU: a material settles into frames, and height and emission are said unseen.
    #[test]
    fn it_draws_a_material() {
        let mut p = LangsommarPreview::new().expect("a GPU");
        assert_eq!(p.info().unseen, vec![Channel::Height, Channel::Emission]);
        p.resize(64, 64);
        p.set_environment("backlit");
        let image = Image8 { width: 2, height: 2, rgba: [200u8, 60, 40, 255].repeat(4) };
        p.set_material(&[Map { channel: Channel::BaseColor, image: image.clone() }, Map { channel: Channel::Subsurface, image }], false).unwrap();
        let mut n = 0;
        while let Some(f) = p.frame().unwrap() {
            assert_eq!((f.width, f.height, f.rgba.len()), (64, 64, 64 * 64 * 4));
            n += 1;
        }
        assert!(n > 0);
        assert!(p.frame().unwrap().is_none(), "settled");
    }
}
