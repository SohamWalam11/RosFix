//! `rosfix confirm LAUNCH`: confirm findings at runtime, in a throwaway Docker container.
//!
//! The workspace is mounted read-only into an official `ros:<distro>` image, copied, built with
//! colcon and launched for a few seconds. Then the script prints the running nodes, each node's
//! parameters (`ros2 param dump`) and the topics, and stops. Each static finding that names a
//! node is then marked confirmed, not reproduced, or unknown from that evidence:
//!
//! - P003 (value not declared): confirmed when the running node has no such parameter;
//! - P004 and other errors that name a node: confirmed when that node is not running;
//! - every launched node that is not running is listed as well.
//!
//! The container has no network unless `--deps` asks for `rosdep install`; nothing is written
//! to the workspace.

use crate::engine::Analysis;
use crate::rules::Severity;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MARK: &str = "@@rosfix ";

/// The bash script run inside the container.
pub fn script(pkg: &str, launch_file: &str, seconds: u32, deps: bool) -> String {
    let deps = if deps {
        "apt-get update -qq >/dev/null 2>&1; rosdep update -q >/dev/null 2>&1; \
         rosdep install --from-paths src -y --ignore-src -r >/dev/null 2>&1 || true\n"
    } else {
        ""
    };
    format!(
        r#"set -u
source /opt/ros/$ROS_DISTRO/setup.bash
mkdir -p /tmp/ws && cp -r /ws /tmp/ws/src && cd /tmp/ws
{deps}if ! colcon build --symlink-install --event-handlers console_direct- >/tmp/build.log 2>&1; then
  echo "{MARK}build-failed"; tail -n 40 /tmp/build.log; exit 0
fi
source install/setup.bash
ros2 launch {pkg} {launch_file} >/tmp/launch.log 2>&1 &
sleep {seconds}
echo "{MARK}nodes"
ros2 node list 2>/dev/null
for n in $(ros2 node list 2>/dev/null); do
  echo "{MARK}params $n"
  timeout 10 ros2 param dump "$n" 2>/dev/null
done
echo "{MARK}topics"
ros2 topic list -t 2>/dev/null
echo "{MARK}log"
tail -n 60 /tmp/launch.log
kill %1 2>/dev/null; sleep 1
"#
    )
}

/// What the container saw.
#[derive(Debug, Default, Serialize)]
pub struct Runtime {
    pub build_failed: Option<String>,
    pub nodes: BTreeSet<String>,
    /// Node -> flattened parameter name -> value text.
    pub params: BTreeMap<String, BTreeMap<String, String>>,
    pub topics: Vec<String>,
    pub log: String,
}

fn flatten(prefix: &str, y: &yaml_rust2::Yaml, out: &mut BTreeMap<String, String>) {
    use yaml_rust2::Yaml;
    match y {
        Yaml::Hash(h) => {
            for (k, v) in h {
                let k = k
                    .as_str()
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{k:?}"));
                let name = if prefix.is_empty() {
                    k
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&name, v, out);
            }
        }
        Yaml::Real(s) | Yaml::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        Yaml::Integer(i) => {
            out.insert(prefix.to_string(), i.to_string());
        }
        Yaml::Boolean(b) => {
            out.insert(prefix.to_string(), b.to_string());
        }
        other => {
            out.insert(prefix.to_string(), format!("{other:?}"));
        }
    }
}

/// Parses the script's output.
pub fn parse(output: &str) -> Runtime {
    let mut rt = Runtime::default();
    let mut section = String::new();
    let mut body = String::new();
    let close = |section: &str, body: &str, rt: &mut Runtime| {
        let lines = || body.lines().map(str::trim).filter(|l| !l.is_empty());
        if section == "build-failed" {
            rt.build_failed = Some(body.to_string());
        } else if section == "nodes" {
            rt.nodes.extend(lines().map(str::to_string));
        } else if let Some(node) = section.strip_prefix("params ") {
            let mut flat = BTreeMap::new();
            if let Ok(docs) = yaml_rust2::YamlLoader::load_from_str(body) {
                for d in &docs {
                    // `/node: {ros__parameters: {...}}`
                    if let Some(h) = d.as_hash() {
                        for (_, v) in h {
                            flatten("", &v["ros__parameters"], &mut flat);
                        }
                    }
                }
            }
            rt.params.insert(node.to_string(), flat);
        } else if section == "topics" {
            rt.topics.extend(lines().map(str::to_string));
        } else if section == "log" {
            rt.log = body.to_string();
        }
    };
    for line in output.lines() {
        if let Some(s) = line.strip_prefix(MARK) {
            close(&section, &body, &mut rt);
            section = s.trim().to_string();
            body.clear();
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    close(&section, &body, &mut rt);
    rt
}

#[derive(Debug, Serialize, PartialEq, Eq, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Confirmed,
    NotReproduced,
    Unknown,
}

#[derive(Debug, Serialize)]
pub struct Verdict {
    pub rule: &'static str,
    pub at: String,
    pub message: String,
    pub status: Status,
    pub evidence: String,
}

/// The backticked words of a message, in order.
fn ticks(m: &str) -> Vec<&str> {
    m.split('`').skip(1).step_by(2).collect()
}

/// The node a message names (`... node `/x` ...`), as a fully qualified name.
fn node_of(m: &str) -> Option<String> {
    let i = m.find("node `")? + "node `".len();
    let n = m[i..].split('`').next()?;
    Some(if n.starts_with('/') {
        n.to_string()
    } else {
        format!("/{n}")
    })
}

fn running<'a>(rt: &'a Runtime, node: &str) -> Option<&'a str> {
    // A node launched without a namespace may run under one (or the other way round).
    rt.nodes
        .iter()
        .map(String::as_str)
        .find(|n| *n == node || n.ends_with(node))
}

pub fn verdicts(a: &Analysis, rt: &Runtime) -> Vec<Verdict> {
    let mut out = Vec::new();
    for d in &a.diagnostics {
        let node = node_of(&d.message);
        let (status, evidence) = match (d.rule, node.as_deref()) {
            (_, Some(n)) if running(rt, n).is_none() && d.severity == Severity::Error => {
                (Status::Confirmed, format!("node {n} is not running"))
            }
            ("P003", Some(n)) => match (running(rt, n), ticks(&d.message).first()) {
                (Some(live), Some(p)) => match rt.params.get(live) {
                    Some(ps) if ps.contains_key(*p) => (
                        Status::NotReproduced,
                        format!("{live} has parameter {p} = {}", ps[*p]),
                    ),
                    Some(_) => (
                        Status::Confirmed,
                        format!("{live} runs without a parameter {p}: the value was ignored"),
                    ),
                    None => (Status::Unknown, format!("no parameter dump of {live}")),
                },
                _ => (Status::Unknown, format!("node {n} is not running")),
            },
            (_, Some(n)) if d.severity == Severity::Error => {
                (Status::NotReproduced, format!("node {n} is running"))
            }
            _ => (
                Status::Unknown,
                "no runtime check for this rule".to_string(),
            ),
        };
        out.push(Verdict {
            rule: d.rule,
            at: crate::why::at(a, d.loc),
            message: d.message.clone(),
            status,
            evidence,
        });
    }
    out
}

/// The launch graph to run when none is named: the only top-level launch file (one that no
/// other launch file includes). With several, the error lists them.
pub fn pick_launch(a: &Analysis) -> Result<usize, String> {
    let included: BTreeSet<crate::source::FileId> = a
        .graph
        .roots
        .iter()
        .flat_map(|r| r.includes.iter().map(|(f, _)| *f))
        .collect();
    let top: Vec<usize> = (0..a.graph.roots.len())
        .filter(|&i| !included.contains(&a.graph.roots[i].root))
        .collect();
    match top.as_slice() {
        [i] => Ok(*i),
        [] => Err("the workspace has no launch file to run".into()),
        many => Err(format!(
            "the workspace has {} top-level launch files; name the one to run, for example \
             `rosfix confirm {}`:\n  {}",
            many.len(),
            a.index.file(a.graph.roots[many[0]].root).rel_path,
            many.iter()
                .map(|i| a.index.file(a.graph.roots[*i].root).rel_path.clone())
                .collect::<Vec<_>>()
                .join("\n  ")
        )),
    }
}

/// Launched nodes (fully qualified, from the launch graph of `root_file`) that are not running.
pub fn missing_nodes(a: &Analysis, root_file: crate::source::FileId, rt: &Runtime) -> Vec<String> {
    let mut v: BTreeSet<String> = BTreeSet::new();
    for (r, _, n) in a.graph.instances() {
        if a.graph.roots[r].root != root_file {
            continue;
        }
        if let Some(fq) = &n.fq_name
            && running(rt, fq).is_none()
        {
            v.insert(fq.clone());
        }
    }
    v.into_iter().collect()
}

pub fn text(rt: &Runtime, missing: &[String], vs: &[Verdict]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    if let Some(log) = &rt.build_failed {
        let _ = writeln!(s, "the workspace did not build in the container:\n{log}");
        return s;
    }
    let _ = writeln!(
        s,
        "{} node(s) running, {} topic(s)",
        rt.nodes.len(),
        rt.topics.len()
    );
    for n in missing {
        let _ = writeln!(s, "  launched but not running: {n}");
    }
    for st in [Status::Confirmed, Status::NotReproduced] {
        for v in vs.iter().filter(|v| v.status == st) {
            let label = match st {
                Status::Confirmed => "confirmed     ",
                _ => "not reproduced",
            };
            let _ = writeln!(
                s,
                "  {label} {} {}  {}\n      {}",
                v.rule, v.at, v.message, v.evidence
            );
        }
    }
    let unknown = vs.iter().filter(|v| v.status == Status::Unknown).count();
    if unknown > 0 {
        let _ = writeln!(s, "  {unknown} finding(s) have no runtime check");
    }
    if !missing.is_empty() && !rt.log.trim().is_empty() {
        let _ = writeln!(s, "launch log (last lines):\n{}", rt.log.trim_end());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: &str = "noise from colcon\n@@rosfix nodes\n/talker\n/robot_state_publisher\n\
@@rosfix params /talker\n/talker:\n  ros__parameters:\n    rate: 20.0\n    qos:\n      depth: 10\n    use_sim_time: false\n\
@@rosfix params /robot_state_publisher\n/robot_state_publisher:\n  ros__parameters:\n    publish_frequency: 20.0\n\
@@rosfix topics\n/chatter [std_msgs/msg/String]\n/tf [tf2_msgs/msg/TFMessage]\n@@rosfix log\n[INFO] started\n";

    #[test]
    fn parses_nodes_parameters_and_topics() {
        let rt = parse(OUT);
        assert!(rt.build_failed.is_none());
        assert_eq!(rt.nodes.len(), 2);
        assert_eq!(rt.params["/talker"]["rate"], "20.0");
        assert_eq!(rt.params["/talker"]["qos.depth"], "10");
        assert_eq!(rt.params["/talker"]["use_sim_time"], "false");
        assert_eq!(rt.topics.len(), 2);
        assert!(rt.log.contains("started"));
        let failed = parse("@@rosfix build-failed\nCMake Error at x\n");
        assert!(failed.build_failed.unwrap().contains("CMake Error"));
    }

    #[test]
    fn script_never_writes_the_mounted_workspace() {
        let s = script("demo", "talker.launch.py", 15, false);
        assert!(s.contains("cp -r /ws /tmp/ws/src"));
        assert!(s.contains("ros2 launch demo talker.launch.py"));
        assert!(!s.contains("rosdep"));
        assert!(script("demo", "x.launch.py", 5, true).contains("rosdep install"));
    }

    #[test]
    fn findings_get_runtime_verdicts() {
        let rt = parse(OUT);
        assert_eq!(
            node_of("`fram` is not declared by node `/talker` (x)"),
            Some("/talker".into())
        );
        assert_eq!(
            ticks("`fram` is not declared by node `/talker`"),
            ["fram", "/talker"]
        );
        assert!(running(&rt, "/talker").is_some());
        assert!(running(&rt, "/listener").is_none());
        // Full verdicts over a real analysis.
        let dir = tempfile::tempdir().unwrap();
        let w = |rel: &str, t: &str| {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(
            "demo/package.xml",
            r#"<package format="3"><name>demo</name><version>0.0.0</version><description>d</description><maintainer email="a@b.c">a</maintainer><license>MIT</license><depend>rclcpp</depend><export><build_type>ament_cmake</build_type></export></package>"#,
        );
        w(
            "demo/CMakeLists.txt",
            "cmake_minimum_required(VERSION 3.8)\nproject(demo)\nfind_package(rclcpp REQUIRED)\nadd_executable(talker src/talker.cpp)\ninstall(TARGETS talker DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch config DESTINATION share/${PROJECT_NAME})\nament_package()\n",
        );
        w(
            "demo/src/talker.cpp",
            "#include <rclcpp/rclcpp.hpp>\nclass T : public rclcpp::Node {\npublic:\n  T() : Node(\"talker\") { declare_parameter(\"rate\", 10.0); }\n};\nint main(int c, char** v) { rclcpp::init(c, v); rclcpp::spin(std::make_shared<T>()); }\n",
        );
        w(
            "demo/config/talker.yaml",
            "talker:\n  ros__parameters:\n    rate: 20.0\n    fram: odom\n",
        );
        w(
            "demo/launch/talker.launch.py",
            "import os\nfrom ament_index_python.packages import get_package_share_directory\nfrom launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    cfg = os.path.join(get_package_share_directory('demo'), 'config', 'talker.yaml')\n    return LaunchDescription([Node(package='demo', executable='talker', name='talker', parameters=[cfg])])\n",
        );
        let a = crate::engine::analyze(
            dir.path(),
            &crate::config::Config::default(),
            &crate::engine::Options::default(),
        );
        let vs = verdicts(&a, &rt);
        let p003 = vs.iter().find(|v| v.rule == "P003").expect("P003");
        assert_eq!(p003.status, Status::Confirmed, "{vs:#?}");
        // The same finding is not reproduced when the running node does have the parameter.
        let mut rt2 = parse(OUT);
        rt2.params
            .get_mut("/talker")
            .unwrap()
            .insert("fram".into(), "odom".into());
        let again = verdicts(&a, &rt2);
        let p003 = again.iter().find(|v| v.rule == "P003").unwrap();
        assert_eq!(p003.status, Status::NotReproduced);
        // One launch file: picked without naming it.
        assert_eq!(pick_launch(&a), Ok(0));
        let root = a.graph.roots[0].root;
        assert!(missing_nodes(&a, root, &rt).is_empty());
        let empty = Runtime::default();
        assert_eq!(missing_nodes(&a, root, &empty), ["/talker"]);
        assert!(text(&rt, &[], &vs).contains("confirmed"));
    }
}
