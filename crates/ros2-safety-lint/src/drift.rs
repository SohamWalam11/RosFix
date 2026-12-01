//! `rosfix drift`: the parameters rosfix works out from the files against the values a
//! running system reports (`ros2 param dump`).
//!
//! For every node in the dump, each parameter whose value the files set (or whose default
//! the code declares) is compared with the live value. Reported:
//!
//! - `value_differs`: the live value is not the one the files give, so something else set
//!   it (a `ros2 param set`, a different launch, an override the analysis did not see);
//! - `not_applied`: the files set a parameter the running node does not have, so ROS 2
//!   dropped the value (a misspelled name, the wrong node key, a parameter not declared);
//! - `node_not_launched`: a running node no launch file of the workspace starts.
//!
//! Values that are not literals in the files (substitutions, computed values) are skipped.

use crate::engine::Analysis;
use serde::Serialize;
use std::collections::BTreeMap;
use yaml_rust2::{Yaml, YamlLoader};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    ValueDiffers,
    NotApplied,
    NodeNotLaunched,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub kind: Kind,
    pub node: String,
    pub param: Option<String>,
    pub expected: Option<String>,
    pub live: Option<String>,
    /// Where the files give the expected value (file:line).
    pub location: Option<String>,
    pub message: String,
}

/// A scalar or list in a canonical text form, so `2`, `2.0` and `2.00` compare equal and
/// quoting does not matter.
fn canon(y: &Yaml) -> Option<String> {
    Some(match y {
        Yaml::Integer(i) => format!("{}", *i as f64),
        Yaml::Real(r) => format!("{}", r.parse::<f64>().ok()?),
        Yaml::Boolean(b) => b.to_string(),
        Yaml::String(s) => s.clone(),
        Yaml::Array(a) => {
            let v: Option<Vec<String>> = a.iter().map(canon).collect();
            format!("[{}]", v?.join(", "))
        }
        Yaml::Null => "null".into(),
        _ => return None,
    })
}

/// The canonical form of a value as written in a file, or None when it is not a literal.
fn canon_text(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.contains("$(") || t.starts_with('@') || t == "(default in source)" {
        return None;
    }
    let docs = YamlLoader::load_from_str(t).ok()?;
    canon(docs.first()?)
}

fn flatten(prefix: &str, y: &Yaml, out: &mut BTreeMap<String, Yaml>) {
    match y {
        Yaml::Hash(h) => {
            for (k, v) in h {
                let Some(k) = k.as_str() else { continue };
                let name = if prefix.is_empty() {
                    k.to_string()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&name, v, out);
            }
        }
        _ => {
            out.insert(prefix.to_string(), y.clone());
        }
    }
}

/// Node (fully qualified) → parameter → value, from one or more `ros2 param dump` outputs.
pub fn read_dump(text: &str) -> Result<BTreeMap<String, BTreeMap<String, Yaml>>, String> {
    let docs = YamlLoader::load_from_str(text).map_err(|e| e.to_string())?;
    let mut out = BTreeMap::new();
    for d in &docs {
        let Yaml::Hash(h) = d else { continue };
        for (k, v) in h {
            let Some(node) = k.as_str() else { continue };
            let params = &v["ros__parameters"];
            if params.is_badvalue() {
                continue;
            }
            let node = if node.starts_with('/') {
                node.to_string()
            } else {
                format!("/{node}")
            };
            let mut flat = BTreeMap::new();
            flatten("", params, &mut flat);
            out.insert(node, flat);
        }
    }
    if out.is_empty() {
        return Err(
            "no `<node>: ros__parameters:` section; expected `ros2 param dump` output".into(),
        );
    }
    Ok(out)
}

pub fn compare(a: &Analysis, dump: &BTreeMap<String, BTreeMap<String, Yaml>>) -> Vec<Item> {
    let mut items = Vec::new();
    for (node, live) in dump {
        let reports = crate::why::why(a, node, None);
        let Some(r) = reports.iter().find(|r| &r.node == node) else {
            items.push(Item {
                kind: Kind::NodeNotLaunched,
                node: node.clone(),
                param: None,
                expected: None,
                live: None,
                location: None,
                message: format!(
                    "`{node}` is running, but no launch file of the workspace starts it"
                ),
            });
            continue;
        };
        for c in &r.params {
            let set = c.layers.iter().any(|l| l.kind == "set");
            let Some(eff) = c.layers.iter().find(|l| l.effective) else {
                continue;
            };
            let expected = eff.value.as_deref().and_then(canon_text);
            match live.get(&c.name) {
                None if set => items.push(Item {
                    kind: Kind::NotApplied,
                    node: node.clone(),
                    param: Some(c.name.clone()),
                    expected: eff.value.clone(),
                    live: None,
                    location: Some(eff.at.clone()),
                    message: format!(
                        "`{node}` has no parameter `{}`: the value set at {} was dropped",
                        c.name, eff.at
                    ),
                }),
                Some(v) => {
                    let (Some(exp), Some(got)) = (expected, canon(v)) else {
                        continue;
                    };
                    if exp != got {
                        items.push(Item {
                            kind: Kind::ValueDiffers,
                            node: node.clone(),
                            param: Some(c.name.clone()),
                            expected: Some(exp.clone()),
                            live: Some(got.clone()),
                            location: Some(eff.at.clone()),
                            message: format!(
                                "`{node}` `{}` is {got} at runtime; the files give {exp} ({})",
                                c.name, eff.at
                            ),
                        });
                    }
                }
                None => {}
            }
        }
    }
    items.sort_by(|x, y| (x.kind, &x.node, &x.param).cmp(&(y.kind, &y.node, &y.param)));
    items
}

pub fn text(items: &[Item], nodes: usize) -> String {
    if items.is_empty() {
        return format!("No drift: {nodes} running node(s) match what the files give.\n");
    }
    let mut s = String::new();
    for i in items {
        let tag = match i.kind {
            Kind::ValueDiffers => "value differs",
            Kind::NotApplied => "not applied",
            Kind::NodeNotLaunched => "not launched",
        };
        s.push_str(&format!("{tag:<14} {}\n", i.message));
    }
    s.push_str(&format!(
        "\n{} item(s) across {nodes} running node(s)\n",
        items.len()
    ));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dump_is_flattened_and_values_canonical() {
        let d = read_dump("/ns/talker:\n  ros__parameters:\n    rate: 2.0\n    filter:\n      window: 3\n    names: [a, 'b']\nlistener:\n  ros__parameters:\n    use_sim_time: false\n").unwrap();
        assert_eq!(canon(&d["/ns/talker"]["rate"]), canon_text("2"));
        assert_eq!(
            canon(&d["/ns/talker"]["filter.window"]).as_deref(),
            Some("3")
        );
        assert_eq!(canon(&d["/ns/talker"]["names"]), canon_text("['a', \"b\"]"));
        assert!(d.contains_key("/listener"));
        assert_eq!(canon_text("$(find-pkg-share x)/a.yaml"), None);
        assert!(read_dump("a: 1\n").is_err());
    }
}
