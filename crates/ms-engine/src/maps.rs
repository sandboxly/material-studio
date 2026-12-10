//! A material's finished maps: what the preview and every exporter receive. One place, so the
//! preview always shows what an export will contain.
//!
//! ARBOR STUDIO reads it too (since 2026-12-10): an Arbor material linked to a `.msgraph` is baked
//! by Arbor through `Graph::from_json`, `Engine::evaluate` and this function (arbor-studio
//! `src/msbake.rs`; the design is Langsommar's `docs/arbor-ms-interop.md`). A change here is a
//! change to every tree wearing a Material Studio material: keep the merge of opacity into the
//! albedo's alpha, and the channel ids (`Channel::id`), which Arbor's bakes and exports name.
use crate::{Engine, EngineError, Image8};
use ms_graph::{Channel, Graph};

/// One texture of the final material.
#[derive(Clone, Debug)]
pub struct Map {
    pub channel: Channel,
    pub image: Image8,
}

/// Reads the connected channels of an evaluated graph, merging opacity into base color alpha
/// (where both Godot's StandardMaterial3D and the game's alpha cut read it). Without a base
/// color, opacity goes on a white one so it still takes effect. The bool says whether there
/// was opacity.
pub fn collect_maps(engine: &Engine, g: &Graph) -> Result<(Vec<Map>, bool), EngineError> {
    let mut maps = Vec::new();
    let mut opacity = None;
    for c in Channel::ALL {
        let Some(node) = g.output_for(c) else { continue };
        if g.input_of(node.id, "input").is_none() {
            continue;
        }
        let image = engine.read(node.id)?.to_image8();
        if c == Channel::Opacity {
            opacity = Some(image);
        } else {
            maps.push(Map { channel: c, image });
        }
    }
    let has_opacity = opacity.is_some();
    if let Some(op) = opacity {
        let pos = maps.iter().position(|m| m.channel == Channel::BaseColor);
        let index = pos.unwrap_or_else(|| {
            maps.push(Map {
                channel: Channel::BaseColor,
                image: Image8 { width: op.width, height: op.height, rgba: vec![255; op.rgba.len()] },
            });
            maps.len() - 1
        });
        let base = &mut maps[index].image;
        for (px, o) in base.rgba.chunks_exact_mut(4).zip(op.rgba.chunks_exact(4)) {
            px[3] = o[0];
        }
    }
    Ok((maps, has_opacity))
}
