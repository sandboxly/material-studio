//! PNG files as every export writes them.
use crate::ExportError;
use ms_engine::Map;
use ms_graph::Channel;
use std::path::{Path, PathBuf};

/// Writes through a temp file and a rename, so a running editor or game never reads a
/// partial file.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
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
pub(crate) fn encode_png(m: &Map, has_opacity: bool) -> Result<Vec<u8>, ExportError> {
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
    let e = |e: png::EncodingError| ExportError::Png(e.to_string());
    let mut w = enc.write_header().map_err(e)?;
    w.write_image_data(&data).map_err(e)?;
    w.finish().map_err(e)?;
    Ok(out)
}

