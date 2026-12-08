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

pub fn texture_property(c: Channel) -> Option<&'static str> {
    match c {
        Channel::BaseColor => Some("albedo_texture"),
        Channel::Normal => Some("normal_texture"),
        Channel::Roughness => Some("roughness_texture"),
        Channel::Metallic => Some("metallic_texture"),
        Channel::AmbientOcclusion => Some("ao_texture"),
        Channel::Height => Some("heightmap_texture"),
        Channel::Emission => Some("emission_texture"),
        // Stored in the base color's alpha.
        Channel::Opacity => None,
    }
}

/// Which properties a material needs given the channels it has. Includes values whose Godot
/// defaults would silently disable a texture, e.g. `metallic` is 0 and `emission` is black.
pub fn material_spec(channels: &[Channel], has_opacity: bool) -> MaterialSpec {
    use ScalarValue::*;
    let mut s = MaterialSpec::default();
    for &c in channels {
        if let Some(p) = texture_property(c) {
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
