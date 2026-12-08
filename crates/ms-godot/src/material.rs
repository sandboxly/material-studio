//! Maps graph outputs to `StandardMaterial3D` properties. Export and preview both use this,
//! so the preview always shows what the exported material will contain.
use crate::GodotError;
use ms_engine::{Engine, Image8};
use ms_graph::{Channel, Graph};
use std::collections::BTreeMap;

/// One texture of the final material.
#[derive(Clone, Debug)]
pub struct Map {
    pub channel: Channel,
    pub image: Image8,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScalarValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Color([f32; 4]),
}

/// Godot property name → texture channel, and property name → value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialSpec {
    pub textures: BTreeMap<&'static str, Channel>,
    pub values: BTreeMap<&'static str, ScalarValue>,
}

/// The `StandardMaterial3D` texture slots a channel's map goes into (one file, any number
/// of slots).
pub fn texture_properties(c: Channel) -> &'static [&'static str] {
    match c {
        Channel::BaseColor => &["albedo_texture"],
        Channel::Normal => &["normal_texture"],
        Channel::Roughness => &["roughness_texture"],
        Channel::Metallic => &["metallic_texture"],
        Channel::AmbientOcclusion => &["ao_texture"],
        Channel::Height => &["heightmap_texture"],
        Channel::Emission => &["emission_texture"],
        // Stored in the base color's alpha.
        Channel::Opacity => &[],
        // Godot splits what the map means in two. Transmittance is the light that comes out
        // of the far side (`exp(-(8.25 z / depth)^2) * colour.rgb * colour.a * light *
        // clamp(boost - N.L)`, z the thickness the shadow map measures): its texture is the
        // map itself, so the hue tints the light and the brightness scales it. Screen-space
        // scattering is the soft, wrapped look of the lit side; its texture is read as `.r`
        // only, so the same file gives a strength from the red channel, which for the warm
        // colours of wax, skin and leaves follows the brightness (red also travels furthest
        // through real tissue).
        Channel::Subsurface => &["subsurf_scatter_texture", "subsurf_scatter_transmittance_texture"],
    }
}

/// How far light gets through a subsurface material in world units: the transmitted light
/// falls to 1/e at `SUBSURFACE_DEPTH / 8.25` of thickness. 0.25 lets the rim of a candle-sized
/// object (a few centimetres) glow when backlit while a fist-thick body stays dark; it is a
/// material-wide constant because a texture cannot know the mesh's thickness.
pub const SUBSURFACE_DEPTH: f32 = 0.25;
/// Godot's screen-space scattering strength at a white map (scaled by the map's red).
pub const SUBSURFACE_STRENGTH: f32 = 1.0;

/// Which properties a material needs given the channels it has. Includes values whose Godot
/// defaults would silently disable a texture, e.g. `metallic` is 0 and `emission` is black.
pub fn material_spec(channels: &[Channel], has_opacity: bool) -> MaterialSpec {
    use ScalarValue::*;
    let mut s = MaterialSpec::default();
    for &c in channels {
        for &p in texture_properties(c) {
            s.textures.insert(p, c);
        }
        match c {
            Channel::Normal => {
                s.values.insert("normal_enabled", Bool(true));
            }
            Channel::Metallic => {
                s.values.insert("metallic", Float(1.0));
                s.values.insert("metallic_specular", Float(0.5));
            }
            Channel::Roughness => {
                s.values.insert("roughness", Float(1.0));
            }
            Channel::AmbientOcclusion => {
                s.values.insert("ao_enabled", Bool(true));
            }
            Channel::Height => {
                s.values.insert("heightmap_enabled", Bool(true));
                s.values.insert("heightmap_scale", Float(2.0));
            }
            Channel::Emission => {
                s.values.insert("emission_enabled", Bool(true));
                s.values.insert("emission", Color([1.0, 1.0, 1.0, 1.0]));
            }
            Channel::Subsurface => {
                s.values.insert("subsurf_scatter_enabled", Bool(true));
                s.values.insert("subsurf_scatter_strength", Float(SUBSURFACE_STRENGTH));
                s.values.insert("subsurf_scatter_transmittance_enabled", Bool(true));
                // White, so the map alone sets the colour (Godot's default is orange).
                s.values.insert("subsurf_scatter_transmittance_color", Color([1.0, 1.0, 1.0, 1.0]));
                s.values.insert("subsurf_scatter_transmittance_depth", Float(SUBSURFACE_DEPTH));
                // 0: only surfaces facing away from the light transmit, as in life.
                s.values.insert("subsurf_scatter_transmittance_boost", Float(0.0));
            }
            _ => {}
        }
    }
    if has_opacity {
        // BaseMaterial3D.TRANSPARENCY_ALPHA
        s.values.insert("transparency", Int(1));
    }
    s
}

/// Reads the connected channels of an evaluated graph, merging opacity into base color alpha
/// because that is where `StandardMaterial3D` reads it from. Without a base color, opacity
/// goes on a white one so it still takes effect.
pub fn collect_maps(engine: &Engine, g: &Graph) -> Result<(Vec<Map>, bool), GodotError> {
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
