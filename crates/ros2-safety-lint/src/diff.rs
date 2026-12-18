//! `rosfix diff A B`: what differs between two launch configurations of one workspace, for
//! example a simulation and a hardware launch file, or two robots. Nodes are matched by fully
//! qualified name; for each, the effective parameter values (last setting wins, else the
//! declared default), the namespace-resolved remappings and the implementation are compared.
//! This is shadow drift across deployments: the same node, configured differently.

use crate::engine::Analysis;
use crate::facts::NamePattern;
use crate::resolve::{NodeInstance, declared_params, is_load_marker};
use crate::why::at;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Side {
    pub value: String,
    /// Where it comes from (file:line), or the declaration for a default.
    pub at: String,
}

#[derive(Debug, Serialize)]
pub struct Change {
    /// `param`, `remap` or `implementation`.
    pub kind: &'static str,
    pub name: String,
    pub a: Option<Side>,
    pub b: Option<Side>,
}

#[derive(Debug, Serialize)]
pub struct NodeDiff {
    pub node: String,
    pub changes: Vec<Change>,
}

#[derive(Debug, Serialize)]
pub struct Diff {
    pub a: String,
    pub b: String,
    pub only_a: Vec<String>,
    pub only_b: Vec<String>,
    pub nodes: Vec<NodeDiff>,
    /// Graphs with content rosfix could not interpret; differences may be missing.
    pub partial: bool,
}

/// The root launch graph whose file path is `query` or ends with it.
pub fn find_root(a: &Analysis, query: &str) -> Result<usize, String> {
    let q = query.replace('\\', "/");
    let hits: Vec<usize> = a
        .graph
        .roots
        .iter()
        .enumerate()
        .filter(|(_, g)| {
            let p = &a.index.file(g.root).rel_path;
            *p == q || p.ends_with(&format!("/{q}"))
        })
        .map(|(i, _)| i)
        .collect();
    match hits.as_slice() {
        [i] => Ok(*i),
        [] => Err(format!(
            "no launch file matches `{query}` (`rosfix graph` lists the launch files)"
        )),
        _ => Err(format!(
            "`{query}` matches several launch files: {}",
            hits.iter()
                .map(|i| a.index.file(a.graph.roots[*i].root).rel_path.clone())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

fn key(n: &NodeInstance) -> String {
    n.display_name()
}

/// Effective parameters of a node: name → (value, where).
fn effective(a: &Analysis, n: &NodeInstance) -> BTreeMap<String, Side> {
    let mut out = BTreeMap::new();
    for d in declared_params(&a.index, n) {
        if let (NamePattern::Exact(name), Some(v)) = (&d.name, &d.default_text) {
            out.insert(
                name.clone(),
                Side {
                    value: format!("{v} (default)"),
                    at: at(a, d.loc),
                },
            );
        }
    }
    for b in n.params.iter().filter(|b| !is_load_marker(b)) {
        let value = b
            .raw
            .as_deref()
            .map(crate::why::display_value)
            .or_else(|| b.value.as_ref().map(|v| format!("{v:?}")))
            .unwrap_or_else(|| "?".into());
        out.insert(
            b.name.clone(),
            Side {
                value,
                at: at(a, b.value_loc),
            },
        );
    }
    out
}

fn compare_maps(
    kind: &'static str,
    x: BTreeMap<String, Side>,
    mut y: BTreeMap<String, Side>,
) -> Vec<Change> {
    let mut out = Vec::new();
    for (name, sa) in x {
        match y.remove(&name) {
            Some(sb) if sb.value == sa.value => {}
            sb => out.push(Change {
                kind,
                name,
                a: Some(sa),
                b: sb,
            }),
        }
    }
    for (name, sb) in y {
        out.push(Change {
            kind,
            name,
            a: None,
            b: Some(sb),
        });
    }
    out
}

fn remaps(a: &Analysis, n: &NodeInstance) -> BTreeMap<String, Side> {
    n.remaps
        .iter()
        .map(|(from, to, loc)| {
            (
                from.clone(),
                Side {
                    value: to.clone(),
                    at: at(a, *loc),
                },
            )
        })
        .collect()
}

pub fn diff(an: &Analysis, query_a: &str, query_b: &str) -> Result<Diff, String> {
    let (ra, rb) = (find_root(an, query_a)?, find_root(an, query_b)?);
    let ga = &an.graph.roots[ra];
    let gb = &an.graph.roots[rb];
    // A node launched twice under one name keeps its last instance, as ROS would collide.
    let na: BTreeMap<String, &NodeInstance> = ga.nodes.iter().map(|n| (key(n), n)).collect();
    let nb: BTreeMap<String, &NodeInstance> = gb.nodes.iter().map(|n| (key(n), n)).collect();
    let names: BTreeSet<&String> = na.keys().chain(nb.keys()).collect();
    let mut out = Diff {
        a: an.index.file(ga.root).rel_path.clone(),
        b: an.index.file(gb.root).rel_path.clone(),
        only_a: Vec::new(),
        only_b: Vec::new(),
        nodes: Vec::new(),
        partial: ga.partial || gb.partial,
    };
    for name in names {
        let (x, y) = match (na.get(name), nb.get(name)) {
            (Some(x), Some(y)) => (*x, *y),
            (Some(_), None) => {
                out.only_a.push(name.clone());
                continue;
            }
            _ => {
                out.only_b.push(name.clone());
                continue;
            }
        };
        let mut changes = Vec::new();
        let impl_of = |n: &NodeInstance| {
            format!(
                "{}/{}",
                n.pkg.as_deref().unwrap_or("?"),
                n.exec.as_deref().unwrap_or("component")
            )
        };
        if impl_of(x) != impl_of(y) {
            changes.push(Change {
                kind: "implementation",
                name: "package/executable".into(),
                a: Some(Side {
                    value: impl_of(x),
                    at: at(an, x.decl.loc),
                }),
                b: Some(Side {
                    value: impl_of(y),
                    at: at(an, y.decl.loc),
                }),
            });
        }
        changes.extend(compare_maps("param", effective(an, x), effective(an, y)));
        changes.extend(compare_maps("remap", remaps(an, x), remaps(an, y)));
        if !changes.is_empty() {
            out.nodes.push(NodeDiff {
                node: name.clone(),
                changes,
            });
        }
    }
    Ok(out)
}

pub fn text(d: &Diff) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "A: {}\nB: {}\n", d.a, d.b);
    if d.partial {
        let _ = writeln!(
            s,
            "note: part of a launch graph could not be interpreted; some differences may be missing\n"
        );
    }
    for (label, v) in [("only in A", &d.only_a), ("only in B", &d.only_b)] {
        if !v.is_empty() {
            let _ = writeln!(s, "nodes {label}: {}", v.join(", "));
        }
    }
    if !d.only_a.is_empty() || !d.only_b.is_empty() {
        s.push('\n');
    }
    if d.nodes.is_empty() {
        let _ = writeln!(s, "the nodes both launch are configured the same way");
    }
    let side = |x: &Option<Side>| match x {
        Some(v) => format!("{}  ({})", v.value, v.at),
        None => "(not set)".to_string(),
    };
    for n in &d.nodes {
        let _ = writeln!(s, "{}", n.node);
        for c in &n.changes {
            let _ = writeln!(s, "  {} {}", c.kind, c.name);
            let _ = writeln!(s, "    A: {}", side(&c.a));
            let _ = writeln!(s, "    B: {}", side(&c.b));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const PKG: &str = r#"<package format="3"><name>demo</name><version>0.0.0</version>
<description>d</description><maintainer email="a@b.c">a</maintainer><license>MIT</license>
<depend>rclcpp</depend><export><build_type>ament_cmake</build_type></export></package>"#;
    const CMAKE: &str = "cmake_minimum_required(VERSION 3.8)\nproject(demo)\nfind_package(rclcpp REQUIRED)\nadd_executable(talker src/talker.cpp)\nadd_executable(sim_clock src/talker.cpp)\ninstall(TARGETS talker sim_clock DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\nament_package()\n";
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
    fn launch(params: &str, remap: &str, extra: &str) -> String {
        format!(
            "from launch import LaunchDescription\nfrom launch_ros.actions import Node\n\
             def generate_launch_description():\n    return LaunchDescription([\n        \
             Node(package='demo', executable='talker', name='talker', parameters=[{params}], remappings=[{remap}]),\n{extra}    ])\n"
        )
    }

    #[test]
    fn reports_parameter_remap_and_node_differences() {
        let dir = tempfile::tempdir().unwrap();
        let sim = launch(
            "{'rate': 50.0, 'use_sim_time': True}",
            "('/scan', '/sim/scan')",
            "        Node(package='demo', executable='sim_clock', name='clock'),\n",
        );
        let real = launch("{'rate': 50.0}", "", "");
        for (rel, text) in [
            ("demo/package.xml", PKG),
            ("demo/CMakeLists.txt", CMAKE),
            ("demo/src/talker.cpp", NODE),
            ("demo/launch/sim.launch.py", sim.as_str()),
            ("demo/launch/real.launch.py", real.as_str()),
        ] {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let a = crate::engine::analyze(
            dir.path(),
            &crate::config::Config::default(),
            &crate::engine::Options::default(),
        );
        let d = diff(&a, "sim.launch.py", "real.launch.py").unwrap();
        let t = text(&d);
        assert_eq!(d.only_a, ["/clock"], "{t}");
        assert!(d.only_b.is_empty(), "{t}");
        let talker = &d.nodes[0];
        assert_eq!(talker.node, "/talker");
        let names: Vec<(&str, &str)> = talker
            .changes
            .iter()
            .map(|c| (c.kind, c.name.as_str()))
            .collect();
        // `rate` is 50.0 in both and `frame` keeps its default in both: not reported.
        assert_eq!(
            names,
            [("param", "use_sim_time"), ("remap", "/scan")],
            "{t}"
        );
        assert!(talker.changes[0].b.is_none());
        assert!(diff(&a, "missing.launch.py", "real.launch.py").is_err());
    }
}
