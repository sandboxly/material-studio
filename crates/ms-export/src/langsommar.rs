//! The export for LANGSOMMAR: a set as the game reads one (its engine's `msset.rs`):
//! `<folder>/<name>_<map>.png` for albedo, normal, roughness, metallic, ao, subsurface and
//! height, and nothing else. Without a `.tres` beside them the game takes every file that exists, with a
//! metallic map meaning metal 1 and roughness scaled by 1, which is what the maps say.
//!
//! Height since 2026-12-11: the game's surface layer stacks blend one layer over another by it
//! (moss settling into a boulder's hollows first). The channels the game does not read
//! (emission; opacity, kept in the
//! albedo's alpha only for the alpha-cut kind) are not written: a file the game never reads is
//! one the next person mistakes for live. The report names them.
use crate::png_out::{encode_png, write_atomic};
use crate::{valid_name, ExportError};
use ms_engine::{collect_maps, Engine};
use ms_graph::{Channel, Graph};
use std::path::{Path, PathBuf};

/// The channels the game reads from a set, in its order.
pub const GAME_CHANNELS: [Channel; 7] =
    [Channel::BaseColor, Channel::Normal, Channel::Roughness, Channel::Metallic, Channel::AmbientOcclusion, Channel::Subsurface, Channel::Height];

pub struct LangsommarRequest<'a> {
    /// Where the set goes, e.g. `<langsommar>/game/assets/candle/materials`. Made if missing.
    pub folder: &'a Path,
    /// The set's name: the files are `<name>_<map>.png`.
    pub name: &'a str,
}

#[derive(Debug)]
pub struct LangsommarReport {
    pub textures: Vec<PathBuf>,
    /// Connected channels the game does not read, so not written.
    pub skipped: Vec<Channel>,
    /// Files of this set left from an earlier export whose channel is no longer connected.
    pub stale: Vec<PathBuf>,
}

/// The file a channel of the set lands in.
pub fn map_path(req: &LangsommarRequest, c: Channel) -> PathBuf {
    req.folder.join(format!("{}_{}.png", req.name, c.id()))
}

/// Whether any file the export would write is there already (the UI's overwrite warning).
pub fn would_overwrite(req: &LangsommarRequest) -> bool {
    GAME_CHANNELS.iter().any(|c| map_path(req, *c).exists())
}

pub fn export_langsommar(engine: &Engine, g: &Graph, req: &LangsommarRequest) -> Result<LangsommarReport, ExportError> {
    if !valid_name(req.name) {
        return Err(ExportError::BadName(req.name.into()));
    }
    let (maps, has_opacity) = collect_maps(engine, g)?;
    let mut skipped: Vec<Channel> = maps.iter().map(|m| m.channel).filter(|c| !GAME_CHANNELS.contains(c)).collect();
    if has_opacity {
        skipped.push(Channel::Opacity);
    }
    let worn: Vec<_> = maps.iter().filter(|m| GAME_CHANNELS.contains(&m.channel)).collect();
    if worn.is_empty() {
        return Err(ExportError::NothingToExport);
    }
    std::fs::create_dir_all(req.folder)?;
    let mut textures = Vec::new();
    for m in worn {
        let path = map_path(req, m.channel);
        // The albedo without its alpha: no set the game wears is cut.
        write_atomic(&path, &encode_png(m, false)?)?;
        textures.push(path);
    }
    // A map of this set the graph no longer makes (disconnected since an earlier export): the
    // game would still wear it. Named, not deleted: the folder is the person's.
    let stale = GAME_CHANNELS.iter().map(|c| map_path(req, *c)).filter(|p| !textures.contains(p) && p.exists()).collect();
    Ok(LangsommarReport { textures, skipped, stale })
}
