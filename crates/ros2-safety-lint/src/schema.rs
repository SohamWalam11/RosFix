//! `rosfix schema`: a JSON Schema for each launched node's parameter file, so an editor
//! (the YAML language server) checks names, types and declared ranges while typing.
//!
//! A schema only rejects an unknown parameter name when rosfix knows the node's whole
//! parameter list, the same condition under which P003 reports one: nodes that load plugins
//! or declare parameters dynamically stay open where they are open.

use crate::engine::Analysis;
use crate::facts::{Constraint, NamePattern, ParamDecl, ParamType};
use crate::resolve::{declared_params, ImplStatus, NodeInstance};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Parameters every node accepts without declaring them (as in the params agent).
const IMPLICIT: &[&str] = &[
    "use_sim_time",
    "start_type_description_service",
    "start_parameter_event_publisher",
];

#[derive(Debug, Serialize)]
pub struct NodeSchema {
    /// Fully qualified node name, `/ns/name`.
    pub node: String,
    /// File name for `--out`: the node name with `/` replaced, plus `.schema.json`.
    pub file_name: String,
    /// Parameter files (relative paths) the launch graph loads for this node.
    pub param_files: Vec<String>,
    /// False when the node accepts parameters rosfix cannot list (plugins, dynamic names).
    pub closed: bool,
    pub schema: Value,
}

pub fn schemas(a: &Analysis) -> Vec<NodeSchema> {
    let mut out: BTreeMap<String, NodeSchema> = BTreeMap::new();
    for (_, _, n) in a.graph.instances() {
        if n.impl_status != ImplStatus::Resolved {
            continue;
        }
        let Some(fq) = n.fq_name.clone() else {
            continue;
        };
        if out.contains_key(&fq) {
            continue;
        }
        let mut files: BTreeSet<String> = BTreeSet::new();
        for b in &n.params {
            if let Some(f) = b.from_file {
                files.insert(a.index.file(f).rel_path.clone());
            }
        }
        let decls = declared_params(&a.index, n);
        let (schema, closed) = node_schema(&fq, n, &decls, a);
        out.insert(
            fq.clone(),
            NodeSchema {
                // Launch files can give names no file system accepts (quotes, `:`).
                file_name: format!(
                    "{}.schema.json",
                    fq.trim_start_matches('/')
                        .chars()
                        .map(|c| match c {
                            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '.' => c,
                            _ => '_',
                        })
                        .collect::<String>()
                ),
                node: fq,
                param_files: files.into_iter().collect(),
                closed,
                schema,
            },
        );
    }
    out.into_values().collect()
}

fn type_schema(t: ParamType) -> Value {
    let item = |t: &str| json!({"type": "array", "items": {"type": t}});
    match t {
        ParamType::Bool => json!({"type": "boolean"}),
        ParamType::Int => json!({"type": "integer"}),
        ParamType::Double => json!({"type": "number"}),
        ParamType::Str => json!({"type": "string"}),
        ParamType::BoolArray => item("boolean"),
        ParamType::IntArray | ParamType::ByteArray => item("integer"),
        ParamType::DoubleArray => item("number"),
        ParamType::StrArray => item("string"),
        ParamType::Unknown => json!({}),
    }
}

fn leaf(d: &ParamDecl, a: &Analysis) -> Value {
    let mut s = type_schema(d.ty);
    let o = s.as_object_mut().expect("object");
    for c in &d.constraints {
        match c {
            Constraint::Range { min, max } => {
                o.insert("minimum".into(), json!(min));
                o.insert("maximum".into(), json!(max));
            }
            Constraint::Lower { bound, inclusive } => {
                let k = if *inclusive {
                    "minimum"
                } else {
                    "exclusiveMinimum"
                };
                o.insert(k.into(), json!(bound));
            }
            Constraint::Upper { bound, inclusive } => {
                let k = if *inclusive {
                    "maximum"
                } else {
                    "exclusiveMaximum"
                };
                o.insert(k.into(), json!(bound));
            }
            Constraint::OneOf(v) if d.ty == ParamType::Str => {
                o.insert("enum".into(), json!(v));
            }
            Constraint::Size { min, max } => {
                o.insert("minItems".into(), json!(min));
                o.insert("maxItems".into(), json!(max));
            }
            _ => {}
        }
    }
    let f = a.index.file(d.loc.file);
    let (line, _) = f.line_col(d.loc.start);
    let mut desc = format!("Declared in {}:{line}", f.rel_path);
    if let Some(t) = &d.default_text {
        desc.push_str(&format!("; default {t}"));
    }
    o.insert("description".into(), json!(desc));
    s
}

/// The object schema for one level of `ros__parameters`. ROS accepts a dotted name both
/// nested (`a: {b: 1}`) and flat (`a.b: 1`), and any mix, so every level lists the
/// remaining name flat and its first segment as a nested object.
fn level(names: &[(Vec<&str>, Value)], closed: bool) -> Value {
    let mut props = Map::new();
    let mut groups: BTreeMap<&str, Vec<(Vec<&str>, Value)>> = BTreeMap::new();
    for (parts, s) in names {
        props.insert(parts.join("."), s.clone());
        if parts.len() > 1 {
            groups
                .entry(parts[0])
                .or_default()
                .push((parts[1..].to_vec(), s.clone()));
        }
    }
    for (k, sub) in groups {
        let nested = level(&sub, closed);
        // A name can be both a leaf and a prefix (`a` and `a.b`) only with different types;
        // keep the leaf then, since the nested form is ambiguous.
        props.entry(k.to_string()).or_insert(nested);
    }
    json!({"type": "object", "properties": props, "additionalProperties": !closed})
}

fn node_schema(fq: &str, n: &NodeInstance, decls: &[&ParamDecl], a: &Analysis) -> (Value, bool) {
    let has_suffix = decls
        .iter()
        .any(|d| matches!(d.name, NamePattern::Suffix(_)));
    // Top-level names are closed unless the node's whole list is unknown; dotted names are
    // also open when the node loads plugins or has `<prefix>.name` patterns.
    let closed = !n.params_open;
    let dotted_closed = closed && !n.params_open_dotted && !has_suffix;
    let mut names: Vec<(Vec<&str>, Value)> = Vec::new();
    for d in decls {
        if let NamePattern::Exact(x) = &d.name {
            names.push((x.split('.').collect(), leaf(d, a)));
        }
    }
    for i in IMPLICIT {
        if !names.iter().any(|(p, _)| p.len() == 1 && p[0] == *i) {
            names.push((vec![i], json!({"type": "boolean"})));
        }
    }
    let mut params = level(&names, dotted_closed);
    // Undeclared top-level values stay rejected while dotted names (plugins) are allowed,
    // written flat (`FollowPath.max: 1`) or nested (`FollowPath: {max: 1}`).
    if closed && !dotted_closed {
        params["additionalProperties"] = json!({"type": "object"});
        params["patternProperties"] = json!({"\\.": {}});
    }
    // Set by every node through `--ros-args`; allowed in any case.
    params["properties"]["qos_overrides"] = json!({"type": "object"});
    if !params["patternProperties"].is_object() {
        params["patternProperties"] = json!({});
    }
    params["patternProperties"]["^qos_overrides\\."] = json!({});

    let node = json!({
        "type": "object",
        "properties": {"ros__parameters": params},
        "additionalProperties": false,
    });
    // A parameter file names the node by its name, its full name, or its full name without
    // the leading slash; other sections (other nodes, `/**`) are not this schema's concern.
    let name = fq.rsplit('/').next().unwrap_or(fq);
    let mut keys: BTreeSet<String> = BTreeSet::new();
    keys.insert(name.to_string());
    keys.insert(fq.to_string());
    keys.insert(fq.trim_start_matches('/').to_string());
    let top: Map<String, Value> = keys
        .into_iter()
        .map(|k| (k, json!({"$ref": "#/definitions/node"})))
        .collect();
    let schema = json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "title": format!("{fq} parameters (rosfix {})", env!("CARGO_PKG_VERSION")),
        "type": "object",
        "properties": top,
        "additionalProperties": true,
        "definitions": {"node": node},
    });
    (schema, closed)
}

/// The `yaml.schemas` setting of the VS Code YAML extension: each schema file mapped to the
/// parameter files the launch graph loads for that node. `dir` is the schema directory as it
/// should appear in the setting.
pub fn vscode_settings(s: &[NodeSchema], dir: &str) -> Value {
    let mut m = Map::new();
    for x in s {
        if !x.param_files.is_empty() {
            m.insert(
                format!("{}/{}", dir.trim_end_matches('/'), x.file_name),
                json!(x.param_files),
            );
        }
    }
    json!({ "yaml.schemas": m })
}
