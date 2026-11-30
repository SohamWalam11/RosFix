//! `rosfix why <node> [param]`: where a node's parameters come from.
//!
//! The effective configuration of a node is its source-code declarations overridden, in launch
//! order, by parameter files, inline launch values and `SetParameter`s (last source wins).
//! The resolver already records every binding in that order; this module shows the chain for
//! each launch graph that starts the node, so a value that is set in one layer and silently
//! replaced or ignored in another becomes visible.

use crate::engine::Analysis;
use crate::facts::NamePattern;
use crate::resolve::{declared_params, is_load_marker, NodeInstance};
use crate::source::Loc;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Layer {
    /// `declared` (node source / knowledge pack) or `set` (parameter file or launch file).
    pub kind: &'static str,
    pub value: Option<String>,
    /// Type, for declarations.
    pub ty: Option<&'static str>,
    pub at: String,
    /// This layer's value is the one the node gets.
    pub effective: bool,
}

#[derive(Debug, Serialize)]
pub struct ParamChain {
    pub name: String,
    pub layers: Vec<Layer>,
    pub note: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct NodeReport {
    pub node: String,
    /// `package/executable`.
    pub implementation: String,
    pub launched_at: String,
    pub launch_file: String,
    pub params: Vec<ParamChain>,
    /// Declarations could not be determined completely, so "not declared" is not reported.
    pub declarations_open: bool,
}

/// A resolved value as the user would write it: package paths in launch substitution syntax,
/// empty strings quoted.
pub(crate) fn display_value(raw: &str) -> String {
    for (prefix, subst) in [
        ("@share:", "find-pkg-share"),
        ("@prefix:", "find-pkg-prefix"),
    ] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            let (pkg, tail) = rest.split_once('/').unwrap_or((rest, ""));
            let tail = if tail.is_empty() {
                String::new()
            } else {
                format!("/{tail}")
            };
            return format!("$({subst} {pkg}){tail}");
        }
    }
    if raw.trim().is_empty() {
        return "\"\"".to_string();
    }
    raw.to_string()
}

pub(crate) fn at(a: &Analysis, loc: Loc) -> String {
    let f = a.index.file(loc.file);
    if f.text.is_empty() {
        return f.rel_path.clone();
    }
    let (line, _) = f.line_col(loc.start);
    format!("{}:{line}", f.rel_path)
}

/// Does `query` name this node: its fully qualified name, or its last name segment(s)?
fn matches_node(n: &NodeInstance, query: &str) -> bool {
    let q = query.trim_end_matches('/');
    match &n.fq_name {
        Some(fq) => fq == q || (!q.starts_with('/') && fq.ends_with(&format!("/{q}"))),
        None => n.exec.as_deref() == Some(q),
    }
}

fn resolved(n: &NodeInstance) -> bool {
    n.impl_status == crate::resolve::ImplStatus::Resolved
}

fn chain(a: &Analysis, n: &NodeInstance, name: &str) -> ParamChain {
    let decl = declared_params(&a.index, n)
        .into_iter()
        .find(|d| d.name.matches(name));
    let mut layers = Vec::new();
    if let Some(d) = decl {
        layers.push(Layer {
            kind: "declared",
            // Knowledge packs record that a default exists, not its text.
            value: d
                .default_text
                .clone()
                .or_else(|| d.has_default.then(|| "(default in source)".to_string())),
            ty: Some(d.ty.as_str()),
            at: at(a, d.loc),
            effective: false,
        });
    }
    for b in n.params.iter().filter(|b| b.name == name) {
        let value = b
            .raw
            .as_deref()
            .map(display_value)
            .or_else(|| b.value.as_ref().map(|v| format!("{v:?}")));
        layers.push(Layer {
            kind: "set",
            value,
            ty: None,
            at: at(a, b.value_loc),
            effective: false,
        });
    }
    // Last setting wins; without one, the declared default applies.
    let undeclared = decl.is_none() && !n.params_open && resolved(n);
    if !undeclared {
        if let Some(l) = layers.iter_mut().rev().find(|l| l.kind == "set") {
            l.effective = true;
        } else if let Some(l) = layers.first_mut() {
            l.effective = l.value.is_some();
        }
    }
    let note = if undeclared {
        Some("not declared by the node: ROS 2 ignores this value")
    } else if layers.iter().filter(|l| l.kind == "set").count() > 1 {
        Some("set in more than one place: only the last one counts")
    } else if decl.is_some_and(|d| !d.has_default) && !layers.iter().any(|l| l.kind == "set") {
        Some("declared without a default and never set: the node fails or uses an empty value")
    } else {
        None
    };
    ParamChain {
        name: name.to_string(),
        layers,
        note,
    }
}

/// The parameter chains of every launched instance of `node`, one report per launch graph.
pub fn why(a: &Analysis, node: &str, param: Option<&str>) -> Vec<NodeReport> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (r, _, n) in a.graph.instances() {
        if !matches_node(n, node) {
            continue;
        }
        let launch_file = a.index.file(a.graph.roots[r].root).rel_path.clone();
        // The same instance reached through several roots that include one another is the
        // same configuration; show it once per launch site.
        let key = (n.display_name(), n.decl.loc.file, n.decl.loc.start, {
            let mut v: Vec<String> = n
                .params
                .iter()
                .map(|b| format!("{}={:?}", b.name, b.raw))
                .collect();
            v.sort();
            v
        });
        if !seen.insert(key) {
            continue;
        }
        let names: Vec<String> =
            match param {
                Some(p) => vec![p.to_string()],
                None => {
                    let mut s: BTreeSet<String> = n
                        .params
                        .iter()
                        .filter(|b| !is_load_marker(b))
                        .map(|b| b.name.clone())
                        .collect();
                    s.extend(declared_params(&a.index, n).into_iter().filter_map(
                        |d| match &d.name {
                            NamePattern::Exact(x) => Some(x.clone()),
                            _ => None,
                        },
                    ));
                    s.into_iter().collect()
                }
            };
        out.push(NodeReport {
            node: n.display_name(),
            implementation: format!(
                "{}/{}",
                n.pkg.as_deref().unwrap_or("?"),
                n.exec.as_deref().unwrap_or("component")
            ),
            launched_at: at(a, n.decl.loc),
            launch_file,
            params: names.iter().map(|p| chain(a, n, p)).collect(),
            declarations_open: n.params_open || !resolved(n),
        });
    }
    out
}

pub fn text(reports: &[NodeReport], node: &str) -> String {
    use std::fmt::Write;
    if reports.is_empty() {
        return format!(
            "no launched node matches `{node}` (use a fully qualified name such as /ns/name, \
             or the node name; `rosfix graph` lists them)\n"
        );
    }
    let mut s = String::new();
    for r in reports {
        let _ = writeln!(
            s,
            "{}  ({}, launched at {}, graph {})",
            r.node, r.implementation, r.launched_at, r.launch_file
        );
        if r.declarations_open {
            let _ = writeln!(
                s,
                "  note: the node's declarations are not fully known, so undeclared values are not flagged"
            );
        }
        if r.params.is_empty() {
            let _ = writeln!(s, "  no parameters declared or set");
        }
        for p in &r.params {
            let _ = writeln!(s, "  {}", p.name);
            if p.layers.is_empty() {
                let _ = writeln!(s, "    neither declared nor set");
            }
            for l in &p.layers {
                let what = match (l.kind, l.ty) {
                    ("declared", Some(t)) => format!("declared {t}"),
                    (k, _) => k.to_string(),
                };
                let value = l.value.as_deref().unwrap_or("(no default)");
                let mark = if l.effective { "  <- effective" } else { "" };
                let _ = writeln!(s, "    {what:<16} {value:<24} {}{mark}", l.at);
            }
            if let Some(n) = p.note {
                let _ = writeln!(s, "    note: {n}");
            }
        }
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn analyse(files: &[(&str, &str)]) -> (tempfile::TempDir, Analysis) {
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let config = crate::config::Config::default();
        let opts = crate::engine::Options::default();
        let a = crate::engine::analyze(dir.path(), &config, &opts);
        (dir, a)
    }

    const PKG: &str = r#"<package format="3"><name>demo</name><version>0.0.0</version>
<description>d</description><maintainer email="a@b.c">a</maintainer><license>MIT</license>
<depend>rclcpp</depend><export><build_type>ament_cmake</build_type></export></package>"#;
    const CMAKE: &str = "cmake_minimum_required(VERSION 3.8)\nproject(demo)\nfind_package(rclcpp REQUIRED)\nadd_executable(talker src/talker.cpp)\ninstall(TARGETS talker DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch config DESTINATION share/${PROJECT_NAME})\nament_package()\n";
    const NODE: &str = r#"#include <rclcpp/rclcpp.hpp>
class Talker : public rclcpp::Node {
public:
  Talker() : Node("talker") {
    declare_parameter("rate", 10.0);
    declare_parameter("frame", "base_link");
  }
};
int main(int argc, char** argv) { rclcpp::init(argc, argv); rclcpp::spin(std::make_shared<Talker>()); }
"#;
    const PARAMS: &str = "talker:\n  ros__parameters:\n    rate: 20.0\n    fram: odom\n";
    const LAUNCH: &str = r#"import os
from ament_index_python.packages import get_package_share_directory
from launch import LaunchDescription
from launch_ros.actions import Node
def generate_launch_description():
    cfg = os.path.join(get_package_share_directory('demo'), 'config', 'talker.yaml')
    return LaunchDescription([
        Node(package='demo', executable='talker', name='talker',
             parameters=[cfg, {'rate': 50.0}]),
    ])
"#;

    #[test]
    fn values_read_like_launch_files() {
        assert_eq!(
            display_value("@share:nav2_bringup/maps/x.yaml"),
            "$(find-pkg-share nav2_bringup)/maps/x.yaml"
        );
        assert_eq!(display_value("@prefix:demo"), "$(find-pkg-prefix demo)");
        assert_eq!(display_value(""), "\"\"");
        assert_eq!(display_value("20.0"), "20.0");
    }

    #[test]
    fn shows_every_layer_and_the_effective_one() {
        let (_d, a) = analyse(&[
            ("demo/package.xml", PKG),
            ("demo/CMakeLists.txt", CMAKE),
            ("demo/src/talker.cpp", NODE),
            ("demo/config/talker.yaml", PARAMS),
            ("demo/launch/talker.launch.py", LAUNCH),
        ]);
        let r = why(&a, "talker", None);
        assert_eq!(r.len(), 1, "{}", text(&r, "talker"));
        let rate = r[0].params.iter().find(|p| p.name == "rate").unwrap();
        let kinds: Vec<&str> = rate.layers.iter().map(|l| l.kind).collect();
        assert_eq!(kinds, ["declared", "set", "set"], "{}", text(&r, "talker"));
        assert!(rate.layers[2].effective && !rate.layers[1].effective);
        assert_eq!(rate.layers[0].value.as_deref(), Some("10.0"));
        assert!(
            rate.layers[2].at.ends_with("talker.launch.py:9"),
            "{}",
            rate.layers[2].at
        );
        // A misspelled key is shown as ignored; the real parameter keeps its default.
        let fram = r[0].params.iter().find(|p| p.name == "fram").unwrap();
        assert!(fram.note.unwrap().contains("ignores"));
        assert!(fram.layers.iter().all(|l| !l.effective));
        let frame = r[0].params.iter().find(|p| p.name == "frame").unwrap();
        assert!(frame.layers[0].effective, "default applies");
        // Asking for one parameter, by fully qualified name.
        let one = why(&a, "/talker", Some("rate"));
        assert_eq!(one[0].params.len(), 1);
        assert!(why(&a, "listener", None).is_empty());
    }
}
