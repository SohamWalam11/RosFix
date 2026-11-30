//! Sim-time agent: consistent `use_sim_time` across a launch graph.

use super::{Agent, Context};
use crate::catalog::SIM_PACKAGES;
use crate::diag::Diagnostic;
use crate::facts::ParamValue;
use crate::resolve::{NodeInstance, RootGraph};

pub struct SimTimeAgent;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sim {
    True,
    False,
    /// Not set anywhere: ROS default is false.
    Unset,
    Unknown,
}

fn sim_value(n: &NodeInstance) -> Sim {
    match n.param("use_sim_time") {
        None => {
            if n.param_sources_complete {
                Sim::Unset
            } else {
                Sim::Unknown
            }
        }
        Some(b) => match b.value.as_ref().and_then(ParamValue::as_bool).or_else(|| {
            b.raw
                .as_deref()
                .and_then(|r| ParamValue::Str(r.into()).as_bool())
        }) {
            Some(true) => Sim::True,
            Some(false) => Sim::False,
            None => Sim::Unknown,
        },
    }
}

fn is_sim_node(n: &NodeInstance) -> bool {
    n.pkg.as_deref().is_some_and(|p| SIM_PACKAGES.contains(&p))
}

fn has_simulator(root: &RootGraph) -> bool {
    root.nodes.iter().any(is_sim_node)
        || root.external_includes.iter().any(|p| {
            ["gazebo", "gz_sim", "ign_gazebo", "webots", "isaac"]
                .iter()
                .any(|s| p.contains(s))
        })
}

fn has_clock_source(root: &RootGraph) -> bool {
    has_simulator(root)
        || root.nodes.iter().any(|n| {
            n.pkg.as_deref().is_some_and(|p| p.contains("rosbag2"))
                || n.exec.as_deref().is_some_and(|e| e.contains("bag"))
        })
}

impl Agent for SimTimeAgent {
    fn id(&self) -> &'static str {
        "simtime"
    }
    fn title(&self) -> &'static str {
        "Simulated time consistency"
    }
    fn inputs(&self) -> &'static [crate::workspace::FileKind] {
        super::GRAPH_INPUTS
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.graph
            .roots
            .iter()
            .any(|r| r.nodes.len() > 1 || has_simulator(r))
            || cx.ix.code.values().any(|c| !c.wall_stamps.is_empty())
            || cx
                .graph
                .instances()
                .any(|(_, _, n)| sim_value(n) == Sim::True)
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        wall_stamps(cx, out);
        ctor_now(cx, out);
        for root in &cx.graph.roots {
            let nodes: Vec<(&NodeInstance, Sim)> = root
                .nodes
                .iter()
                .filter(|n| !n.conditional && !is_sim_node(n))
                .map(|n| (n, sim_value(n)))
                .collect();
            let true_nodes: Vec<String> = nodes
                .iter()
                .filter(|(_, v)| *v == Sim::True)
                .map(|(n, _)| n.display_name())
                .collect();
            if has_simulator(root) {
                for (n, v) in &nodes {
                    if matches!(v, Sim::False | Sim::Unset) {
                        let how = if *v == Sim::False {
                            "sets `use_sim_time: false`"
                        } else {
                            "does not set `use_sim_time`"
                        };
                        out.push(
                            Diagnostic::new("S002", n.decl.loc, format!("a simulator is launched, but node `{}` {how}, so it runs on wall-clock time", n.display_name()))
                                .help("Pass `use_sim_time: true` (e.g. via a launch argument or `SetParameter(name='use_sim_time', value=True)`)."),
                        );
                    }
                }
                continue;
            }
            if true_nodes.is_empty() {
                continue;
            }
            for (n, v) in &nodes {
                if *v == Sim::False {
                    out.push(
                        Diagnostic::new(
                            "S001",
                            n.decl.loc,
                            format!("node `{}` uses wall-clock time while {} use simulated time", n.display_name(), list(&true_nodes)),
                        )
                        .help("Mixed clocks cause tf `extrapolation` errors. Use one `use_sim_time` launch argument for every node."),
                    );
                }
            }
            if !root.partial
                && !has_clock_source(root)
                && nodes.iter().all(|(_, v)| *v != Sim::Unknown)
            {
                if let Some((n, _)) = nodes.iter().find(|(_, v)| *v == Sim::True) {
                    out.push(Diagnostic::new(
                        "S003",
                        n.decl.loc,
                        format!("{} use simulated time, but nothing in this launch graph publishes `/clock`", list(&true_nodes)),
                    ));
                }
            }
        }
    }
}

/// S004: a node launched with `use_sim_time: true` stamps messages with the wall clock.
/// A stamp counts for a node when it is written in a method of the node's class (any file
/// of its package) or, for a node without a class, anywhere in the node's file.
fn wall_stamps(cx: &Context, out: &mut Vec<Diagnostic>) {
    use std::collections::BTreeSet;
    let mut done: BTreeSet<(usize, usize)> = BTreeSet::new();
    for root in &cx.graph.roots {
        for n in &root.nodes {
            if sim_value(n) != Sim::True {
                continue;
            }
            for &(ifile, idx) in &n.impls {
                let Some(imp) = cx.ix.code.get(&ifile).and_then(|c| c.nodes.get(idx)) else {
                    continue;
                };
                let pkg = cx.ix.file_pkg.get(ifile).copied().flatten();
                let mut files: Vec<&usize> = cx.ix.code.keys().collect();
                files.sort();
                for &f in files {
                    let c = &cx.ix.code[&f];
                    let same = match &imp.class_name {
                        None => f == ifile,
                        Some(_) => {
                            f == ifile
                                || pkg.is_some() && cx.ix.file_pkg.get(f).copied().flatten() == pkg
                        }
                    };
                    if !same || cx.config.is_test_path(&cx.ix.file(f).rel_path) {
                        continue;
                    }
                    for loc in &c.wall_stamps {
                        let class = c
                            .functions
                            .iter()
                            .filter(|fi| fi.start <= loc.start && loc.start < fi.end)
                            .min_by_key(|fi| fi.end - fi.start)
                            .and_then(|fi| fi.class.as_ref());
                        if imp.class_name.is_some() && class != imp.class_name.as_ref() {
                            continue;
                        }
                        if !done.insert((f, loc.start)) {
                            continue;
                        }
                        out.push(
                            Diagnostic::new(
                                "S004",
                                *loc,
                                format!("node `{}` runs with `use_sim_time: true`, but this stamp comes from the wall clock, so its messages are stamped decades ahead of simulated time", n.display_name()),
                            )
                            .related(n.decl.loc, "launched with use_sim_time: true here")
                            .help("Use the node's clock: `now()` / `get_clock()->now()` in C++, `self.get_clock().now()` in Python."),
                        );
                    }
                }
            }
        }
    }
}

/// S005: a sim-time node stores `now()` in its constructor. No `/clock` message has arrived
/// yet, so the ROS clock still reads 0 there; start times and timeouts computed from it are
/// wrong.
fn ctor_now(cx: &Context, out: &mut Vec<Diagnostic>) {
    use std::collections::BTreeSet;
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"(\b\w+_|this->\w+|self\.\w+)\s*=\s*(?:this->|self\.)?(?:now\(\)|get_clock\(\)\s*(?:->|\.)\s*now\(\))").unwrap()
    });
    let mut done: BTreeSet<(usize, usize)> = BTreeSet::new();
    for root in &cx.graph.roots {
        for n in root.nodes.iter().filter(|n| sim_value(n) == Sim::True) {
            for &(f, idx) in &n.impls {
                let Some(code) = cx.ix.code.get(&f) else {
                    continue;
                };
                let Some(imp) = code.nodes.get(idx) else {
                    continue;
                };
                if imp.class_name.is_none() || cx.config.is_test_path(&cx.ix.file(f).rel_path) {
                    continue;
                }
                let text = &cx.ix.file(f).text;
                for fi in code
                    .functions
                    .iter()
                    .filter(|fi| fi.class == imp.class_name && super::code::is_ctor(fi, imp.lang))
                {
                    let body = super::code::slice(text, (fi.start, fi.end));
                    for m in re.find_iter(body) {
                        let start = fi.start + m.start();
                        if !done.insert((f, start)) {
                            continue;
                        }
                        out.push(
                            Diagnostic::new("S005", crate::source::Loc::new(f, start, fi.start + m.end()), format!("node `{}` runs with `use_sim_time: true`, but its constructor stores `now()` before any `/clock` message has arrived, so the value is 0", n.display_name()))
                                .related(n.decl.loc, "launched with use_sim_time: true here")
                                .help("Take the time when it is first needed (in a callback), or wait until the clock has started (rclcpp `get_clock()->wait_until_started()`, Iron and later)."),
                        );
                    }
                }
            }
        }
    }
}

fn list(v: &[String]) -> String {
    let shown: Vec<String> = v.iter().take(3).map(|s| format!("`{s}`")).collect();
    if v.len() > 3 {
        format!("{} and {} more", shown.join(", "), v.len() - 3)
    } else {
        shown.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    #[test]
    fn mixed_and_simulator() {
        let d = analyze_files(&[
            (
                "p/launch/a.launch.py",
                "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        Node(package='a', executable='x', name='x', parameters=[{'use_sim_time': True}]),\n        Node(package='b', executable='y', name='y', parameters=[{'use_sim_time': False}]),\n    ])\n",
            ),
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
        ]);
        assert!(d.iter().any(|x| x.rule == "S001"), "{d:#?}");
        let d = analyze_files(&[
            (
                "p/launch/b.launch.py",
                "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        Node(package='ros_gz_bridge', executable='parameter_bridge'),\n        Node(package='b', executable='y', name='y'),\n    ])\n",
            ),
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
        ]);
        assert!(d.iter().any(|x| x.rule == "S002"), "{d:#?}");
    }

    /// rmf_demos fleet_adapter.launch.xml: an includer passes `use_sim_time:=false`, so the
    /// `unless` branch runs on wall-clock time beside a sim-time node (S001), while the `if`
    /// branch is not taken and must not be reported.
    #[test]
    fn if_unless_branches_follow_the_passed_argument() {
        let inner = r#"<launch>
  <arg name="use_sim_time" default="true"/>
  <group>
    <group if="$(var use_sim_time)">
      <node pkg="p" exec="a" name="in_if"><param name="use_sim_time" value="$(var use_sim_time)"/></node>
    </group>
    <group unless="$(var use_sim_time)">
      <node pkg="p" exec="a" name="in_unless"><param name="use_sim_time" value="$(var use_sim_time)"/></node>
    </group>
  </group>
</launch>"#;
        let top = r#"<launch>
  <node pkg="p" exec="b" name="sim_node"><param name="use_sim_time" value="true"/></node>
  <include file="$(find-pkg-share p)/launch/inner.launch.xml">
    <arg name="use_sim_time" value="false"/>
  </include>
</launch>"#;
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
            (
                "p/CMakeLists.txt",
                "project(p)\nadd_executable(a src/a.cpp)\nadd_executable(b src/b.cpp)\ninstall(TARGETS a b DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\n",
            ),
            (
                "p/src/a.cpp",
                "int main() { auto n = std::make_shared<rclcpp::Node>(\"a\"); }\n",
            ),
            (
                "p/src/b.cpp",
                "int main() { auto n = std::make_shared<rclcpp::Node>(\"b\"); }\n",
            ),
            ("p/launch/inner.launch.xml", inner),
            ("p/launch/top.launch.xml", top),
        ]);
        let s001: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "S001")
            .map(|x| x.message.as_str())
            .collect();
        assert!(s001.iter().any(|m| m.contains("in_unless")), "{s001:#?}");
        assert!(s001.iter().all(|m| !m.contains("in_if")), "{s001:#?}");
    }
}
