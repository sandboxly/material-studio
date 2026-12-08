use ms_graph::{all_defs, ParamKind, PortKind};
use serde_json::{json, Value};

fn kind(k: PortKind) -> &'static str {
    match k {
        PortKind::Gray => "gray",
        PortKind::Color => "color",
    }
}

/// The node catalogue as JSON for the UI.
pub fn catalogue_json() -> String {
    let defs: Vec<Value> = all_defs()
        .iter()
        .map(|d| {
            let params: Vec<Value> = d
                .params
                .iter()
                .map(|p| {
                    let mut v = json!({"name": p.name, "label": p.label});
                    let o = v.as_object_mut().unwrap();
                    match p.kind {
                        ParamKind::Float { min, max, default } => {
                            o.insert("type".into(), "float".into());
                            o.insert("min".into(), min.into());
                            o.insert("max".into(), max.into());
                            o.insert("default".into(), default.into());
                        }
                        ParamKind::Int { min, max, default } => {
                            o.insert("type".into(), "int".into());
                            o.insert("min".into(), min.into());
                            o.insert("max".into(), max.into());
                            o.insert("default".into(), default.into());
                        }
                        ParamKind::Bool { default } => {
                            o.insert("type".into(), "bool".into());
                            o.insert("default".into(), default.into());
                        }
                        ParamKind::Color { default } => {
                            o.insert("type".into(), "color".into());
                            o.insert("default".into(), json!(default));
                        }
                        ParamKind::Enum { options, default } => {
                            o.insert("type".into(), "enum".into());
                            o.insert("options".into(), json!(options));
                            o.insert("default".into(), default.into());
                        }
                        ParamKind::Text { default } => {
                            o.insert("type".into(), "text".into());
                            o.insert("default".into(), default.into());
                        }
                        ParamKind::Gradient => {
                            o.insert("type".into(), "gradient".into());
                            o.insert("default".into(), json!([
                                {"pos": 0.0, "color": [0.0, 0.0, 0.0]},
                                {"pos": 1.0, "color": [1.0, 1.0, 1.0]}
                            ]));
                        }
                    }
                    v
                })
                .collect();
            let inputs: Vec<Value> =
                d.inputs.iter().map(|p| json!({"name": p.name, "kind": kind(p.kind)})).collect();
            json!({
                "kind": d.kind,
                "label": d.label,
                "category": d.category,
                "inputs": inputs,
                "output": d.output.map(kind),
                "params": params,
            })
        })
        .collect();
    Value::Array(defs).to_string()
}
