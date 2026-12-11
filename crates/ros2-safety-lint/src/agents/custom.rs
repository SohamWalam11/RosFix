//! `[[custom_rules]]` in rosfix.toml: simple team rules without writing a plugin.
//!
//! Each rule has an id, a message and exactly one check: a regular expression over file
//! text (optionally with a replacement fix), a parameter every launched node must set (or
//! must not set), a naming pattern for topics or nodes, a QoS for some topics, a range for
//! numeric parameters, a launch argument every launch file declares, or a dependency or
//! file every package must have. `paths`, `packages` and `executables` narrow where it
//! applies. Findings are W004, with the message prefixed by the rule's id.

use super::{Agent, Context, ALL_INPUTS};
use crate::config::{CustomCheck, CustomRule};
use crate::diag::{Diagnostic, Fix, FixSafety, TextEdit};
use crate::facts::{Durability, LaunchItem, ParamValue, Reliability};
use crate::resolve::instance_endpoints;
use crate::source::Loc;
use crate::workspace::FileKind;
use std::collections::HashSet;

pub struct CustomAgent;

impl Agent for CustomAgent {
    fn id(&self) -> &'static str {
        "custom"
    }
    fn title(&self) -> &'static str {
        "Rules from rosfix.toml"
    }
    fn inputs(&self) -> &'static [FileKind] {
        ALL_INPUTS
    }
    fn relevant(&self, cx: &Context) -> bool {
        !cx.config.custom_rules.is_empty()
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        for rule in &cx.config.custom_rules {
            let mut seen = HashSet::new();
            let mut report = |loc: Loc, vars: &[(&str, &str)], fix: Option<Fix>| {
                // A launch file included by two roots yields the same site twice.
                if in_scope(cx, rule, loc) && seen.insert((loc.file, loc.start)) {
                    let d = diagnostic(rule, loc, vars);
                    out.push(match fix {
                        Some(f) => d.fix(f),
                        None => d,
                    });
                }
            };
            check(cx, rule, &mut report);
        }
    }
}

/// Whether a finding at `loc` is inside the rule's `paths` and `packages`.
fn in_scope(cx: &Context, rule: &CustomRule, loc: Loc) -> bool {
    if rule.paths.is_none() && rule.packages.is_empty() {
        return true;
    }
    let path = &cx.ix.file(loc.file).rel_path;
    if let Some(globs) = &rule.paths {
        if !globs.is_match(path) {
            return false;
        }
    }
    if rule.packages.is_empty() {
        return true;
    }
    // The innermost package whose directory holds the file.
    let owner = cx
        .ix
        .packages
        .iter()
        .filter(|p| p.dir.is_empty() || path.starts_with(&format!("{}/", p.dir)))
        .max_by_key(|p| p.dir.len());
    owner.is_some_and(|p| rule.packages.contains(&p.name))
}

/// A number, if the parameter holds one.
fn number(v: &ParamValue) -> Option<f64> {
    match v {
        ParamValue::Int(i) => Some(*i as f64),
        ParamValue::Double(d) => Some(*d),
        _ => None,
    }
}

/// The number shown in messages: integers without a fraction.
fn show_number(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        x.to_string()
    }
}

/// Whether `items` (and the groups and conditions in them) declare the launch argument.
fn declares_arg(items: &[LaunchItem], arg: &str) -> bool {
    items.iter().any(|it| match it {
        LaunchItem::Arg { name, .. } => name == arg,
        LaunchItem::Group { items, .. } | LaunchItem::Cond { items, .. } => {
            declares_arg(items, arg)
        }
        _ => false,
    })
}

fn diagnostic(rule: &CustomRule, loc: Loc, vars: &[(&str, &str)]) -> Diagnostic {
    let mut message = rule.message.clone();
    for (k, v) in vars {
        message = message.replace(&format!("{{{k}}}"), v);
    }
    let d = Diagnostic::new("W004", loc, format!("{}: {message}", rule.id)).severity(rule.severity);
    match &rule.help {
        Some(h) => d.help(h.clone()),
        None => d,
    }
}

/// Receives one finding: where, and the values for the message's placeholders.
type Report<'r> = dyn FnMut(Loc, &[(&str, &str)], Option<Fix>) + 'r;

fn check(cx: &Context, rule: &CustomRule, report: &mut Report) {
    let ix = cx.ix;
    let roots = || {
        cx.graph
            .roots
            .iter()
            .filter(|r| !ix.external_files.contains(&r.root))
    };
    let node_label = |n: &crate::resolve::NodeInstance| {
        n.fq_name
            .clone()
            .or_else(|| n.exec.clone())
            .unwrap_or_else(|| "?".into())
    };
    // Launched nodes the rule applies to (`executables`).
    let nodes = || {
        roots()
            .flat_map(|r| &r.nodes)
            .filter(|n| rule.applies_to_node(n.exec.as_deref()))
    };
    match &rule.check {
        CustomCheck::Pattern {
            regex,
            kinds,
            allow,
            replace,
        } => {
            // rosfix.toml is indexed when plugins are configured; it holds the pattern itself.
            let config_file = ix.plugin_config_file(cx.config);
            for (id, f) in ix.sources.files.iter().enumerate() {
                let kind = ix.kinds[id];
                if ix.external_files.contains(&id)
                    || Some(id) == config_file
                    || (!kinds.is_empty() && !kinds.contains(&kind))
                {
                    continue;
                }
                for c in regex.captures_iter(&f.text) {
                    let m = c.get(0).expect("group 0 always matches");
                    if allow.iter().any(|a| a.is_match(m.as_str())) {
                        continue;
                    }
                    let fix = replace.as_ref().map(|(template, auto)| {
                        let mut text = String::new();
                        c.expand(template, &mut text);
                        Fix {
                            description: format!("Replace `{}` with `{text}`", m.as_str()),
                            safety: if *auto {
                                FixSafety::Safe
                            } else {
                                FixSafety::Suggestion
                            },
                            edits: vec![TextEdit {
                                file: id,
                                start: m.start(),
                                end: m.end(),
                                replacement: text,
                            }],
                        }
                    });
                    report(
                        Loc::new(id, m.start(), m.end()),
                        &[("match", m.as_str())],
                        fix,
                    );
                }
            }
        }
        CustomCheck::NodeRequiresParam(param) => {
            for n in nodes() {
                if !n.params.iter().any(|p| &p.name == param) {
                    let who = node_label(n);
                    report(n.decl.loc, &[("node", &who), ("param", param)], None);
                }
            }
        }
        CustomCheck::NodeForbidsParam { name, value } => {
            for n in nodes() {
                // The last binding wins, as when the node starts.
                let Some(p) = n.params.iter().rev().find(|p| &p.name == name) else {
                    continue;
                };
                let actual = p.value.as_ref().map(|v| v.to_json());
                if let Some(want) = value {
                    if actual.as_ref() != Some(want) {
                        continue;
                    }
                }
                let shown = match (&actual, &p.raw) {
                    (Some(v), _) if !v.is_null() => v.to_string(),
                    (_, Some(raw)) => raw.clone(),
                    _ => "a value".into(),
                };
                let who = node_label(n);
                report(
                    p.value_loc,
                    &[("node", &who), ("param", name), ("value", &shown)],
                    None,
                );
            }
        }
        CustomCheck::TopicName(regex) => {
            for n in nodes() {
                let (endpoints, _) = instance_endpoints(ix, n);
                for e in endpoints {
                    if e.kind.is_topic() && !regex.is_match(&e.name) {
                        report(e.loc, &[("topic", &e.name), ("node", &node_label(n))], None);
                    }
                }
            }
        }
        CustomCheck::NodeName(regex) => {
            for n in nodes() {
                // Unnamed nodes have no name to check.
                if let Some(name) = &n.name {
                    if !regex.is_match(name) {
                        report(n.decl.loc, &[("node", name)], None);
                    }
                }
            }
        }
        CustomCheck::PackageRequires(dep) => {
            for p in &ix.packages {
                if ix.external_files.contains(&p.manifest) || p.name == *dep {
                    continue;
                }
                if !p.deps.iter().any(|d| &d.name == dep) {
                    report(
                        Loc::new(p.manifest, 0, 0),
                        &[("package", &p.name), ("param", dep)],
                        None,
                    );
                }
            }
        }
        CustomCheck::PackageRequiresFile(rel) => {
            for p in &ix.packages {
                if ix.external_files.contains(&p.manifest) {
                    continue;
                }
                let dir = ix.root.join(&p.dir);
                if !dir.join(rel).exists() {
                    report(
                        Loc::new(p.manifest, 0, 0),
                        &[("package", &p.name), ("param", rel)],
                        None,
                    );
                }
            }
        }
        CustomCheck::LaunchRequiresArg(arg) => {
            for r in roots() {
                let Some(lf) = ix.launches.get(&r.root) else {
                    continue;
                };
                // A file rosfix could not fully read may declare it where we cannot see.
                if lf.partial || declares_arg(&lf.items, arg) {
                    continue;
                }
                report(Loc::new(r.root, 0, 0), &[("param", arg)], None);
            }
        }
        CustomCheck::TopicQos {
            topic,
            reliability,
            durability,
        } => {
            for n in nodes() {
                let (endpoints, _) = instance_endpoints(ix, n);
                for e in endpoints {
                    if !e.kind.is_topic() || !topic.is_match(&e.name) {
                        continue;
                    }
                    // Unknown QoS (a profile rosfix cannot evaluate) is not reported.
                    let mut wrong = Vec::new();
                    if let (Some(want), Some(got)) = (reliability, e.qos.reliability) {
                        if *want != got {
                            wrong.push(match got {
                                Reliability::Reliable => "reliable",
                                Reliability::BestEffort => "best_effort",
                            });
                        }
                    }
                    if let (Some(want), Some(got)) = (durability, e.qos.durability) {
                        if *want != got {
                            wrong.push(match got {
                                Durability::Volatile => "volatile",
                                Durability::TransientLocal => "transient_local",
                            });
                        }
                    }
                    if !wrong.is_empty() {
                        report(
                            e.loc,
                            &[
                                ("topic", &e.name),
                                ("node", &node_label(n)),
                                ("value", &wrong.join(", ")),
                            ],
                            None,
                        );
                    }
                }
            }
        }
        CustomCheck::ParamRange { name, min, max } => {
            let outside = |x: f64| min.is_some_and(|lo| x < lo) || max.is_some_and(|hi| x > hi);
            let mut check_one = |pname: &str, v: Option<&ParamValue>, at: Loc, node: &str| {
                let Some(x) = v.and_then(number) else { return };
                if name.is_match(pname) && outside(x) {
                    report(
                        at,
                        &[("param", pname), ("value", &show_number(x)), ("node", node)],
                        None,
                    );
                }
            };
            // Values set in launch files (inline or from parameter files) ...
            for n in nodes() {
                let who = node_label(n);
                for p in &n.params {
                    check_one(&p.name, p.value.as_ref(), p.value_loc, &who);
                }
            }
            // ... and parameter files, also ones no launch file loads.
            if rule.executables.is_empty() {
                for pf in ix.param_files.values() {
                    if ix.external_files.contains(&pf.file) {
                        continue;
                    }
                    for sec in &pf.sections {
                        for p in &sec.params {
                            check_one(&p.name, Some(&p.value), p.value_loc, &sec.node_key);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, RawConfig};
    use crate::engine::{analyze, Options};

    fn run(files: &[(&str, &str)], toml: &str) -> Vec<String> {
        let d = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let raw: RawConfig = toml::from_str(toml).unwrap();
        let config = Config::from_raw(raw, None).unwrap();
        let a = analyze(d.path(), &config, &Options::default());
        let mut out: Vec<String> = a
            .diagnostics
            .iter()
            .filter(|x| x.rule == "W004")
            .map(|x| {
                let f = a.index.file(x.loc.file);
                let (l, c) = f.line_col(x.loc.start);
                format!(
                    "{}:{l}:{c} {} {}",
                    f.rel_path,
                    x.severity.as_str(),
                    x.message
                )
            })
            .collect();
        out.sort();
        out
    }

    const PKG: &str = "<?xml version=\"1.0\"?>\n<package format=\"3\">\n  <name>p</name>\n  \
        <version>0.0.1</version>\n  <description>d</description>\n  \
        <maintainer email=\"a@b.c\">a</maintainer>\n  <license>MIT</license>\n  \
        <exec_depend>launch_ros</exec_depend>\n</package>\n";

    const LAUNCH: &str = "from launch import LaunchDescription\n\
        from launch_ros.actions import Node\n\
        def generate_launch_description():\n    return LaunchDescription([\n        \
        Node(package='demo_nodes_cpp', executable='talker', name='Talker', parameters=[{'use_sim_time': True}]),\n        \
        Node(package='demo_nodes_cpp', executable='listener', name='listener'),\n    ])\n";

    #[test]
    fn pattern_rules_report_matches_except_allowed_ones() {
        let toml = r#"
[[custom_rules]]
id = "no-ip"
pattern = '\b\d{1,3}(\.\d{1,3}){3}\b'
kinds = ["param_yaml"]
allow = ['^127\.']
message = "address `{match}` is hard-coded"
severity = "error"
help = "use a parameter"
"#;
        let got = run(
            &[
                ("p/package.xml", PKG),
                (
                    "p/config/a.yaml",
                    "n:\n  ros__parameters:\n    a: 10.0.0.7\n    b: 127.0.0.1\n",
                ),
                ("p/launch/x.launch.py", "ip = '10.0.0.8'\n"),
            ],
            toml,
        );
        assert_eq!(
            got,
            ["p/config/a.yaml:3:8 error no-ip: address `10.0.0.7` is hard-coded"]
        );
    }

    #[test]
    fn graph_rules_check_parameters_and_names() {
        let toml = r#"
[[custom_rules]]
id = "sim-time"
node_requires_param = "use_sim_time"

[[custom_rules]]
id = "no-sim-time"
node_forbids_param = "use_sim_time"
value = true
severity = "info"

[[custom_rules]]
id = "snake"
node_name = '^[a-z][a-z0-9_]*$'
message = "rename `{node}`"

[[custom_rules]]
id = "lint"
package_requires = "ament_lint_auto"
"#;
        let got = run(
            &[("p/package.xml", PKG), ("p/launch/x.launch.py", LAUNCH)],
            toml,
        );
        assert_eq!(
            got,
            [
                "p/launch/x.launch.py:5:87 info no-sim-time: node `/Talker` sets `use_sim_time` to true",
                "p/launch/x.launch.py:5:9 warning snake: rename `Talker`",
                "p/launch/x.launch.py:6:9 warning sim-time: node `/listener` does not set `use_sim_time`",
                "p/package.xml:1:1 warning lint: package `p` does not depend on `ament_lint_auto`",
            ]
        );
    }

    #[test]
    fn invalid_custom_rules_are_rejected() {
        for bad in [
            "[[custom_rules]]\nid = \"a\"\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\nnode_name = \"y\"\n",
            "[[custom_rules]]\nid = \"a b\"\npattern = \"x\"\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"(\"\n",
            "[[custom_rules]]\nid = \"a\"\nnode_name = \"x\"\nkinds = [\"cpp\"]\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\nvalue = 1\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\nseverity = \"loud\"\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\n[[custom_rules]]\nid = \"a\"\npattern = \"y\"\n",
            "[[custom_rules]]\nid = \"a\"\ntopic_qos = \"x\"\n",
            "[[custom_rules]]\nid = \"a\"\ntopic_qos = \"x\"\nreliability = \"sometimes\"\n",
            "[[custom_rules]]\nid = \"a\"\nparam_range = \"x\"\n",
            "[[custom_rules]]\nid = \"a\"\nparam_range = \"x\"\nmin = 5\nmax = 1\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\nmin = 1\n",
            "[[custom_rules]]\nid = \"a\"\npackage_requires_file = \"../x\"\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\nautofix = true\n",
            "[[custom_rules]]\nid = \"a\"\nnode_name = \"x\"\nreplace = \"y\"\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\nexecutables = [\"e\"]\n",
            "[[custom_rules]]\nid = \"a\"\npattern = \"x\"\npaths = [\"[\"]\n",
        ] {
            let raw: RawConfig = toml::from_str(bad).unwrap();
            assert!(Config::from_raw(raw, None).is_err(), "{bad}");
        }
    }

    const CAM_PKG: &str = "<?xml version=\"1.0\"?>\n<package format=\"3\">\n  <name>cam</name>\n  \
        <version>0.0.1</version>\n  <description>d</description>\n  \
        <maintainer email=\"a@b.c\">a</maintainer>\n  <license>MIT</license>\n  \
        <buildtool_depend>ament_cmake</buildtool_depend>\n  <depend>rclcpp</depend>\n  \
        <depend>sensor_msgs</depend>\n  <export><build_type>ament_cmake</build_type></export>\n</package>\n";
    const CAM_CMAKE: &str = "cmake_minimum_required(VERSION 3.8)\nproject(cam)\n\
        find_package(ament_cmake REQUIRED)\nfind_package(rclcpp REQUIRED)\n\
        find_package(sensor_msgs REQUIRED)\nadd_executable(driver src/driver.cpp)\n\
        ament_target_dependencies(driver rclcpp sensor_msgs)\n\
        install(TARGETS driver DESTINATION lib/${PROJECT_NAME})\nament_package()\n";
    const CAM_CPP: &str = "#include <rclcpp/rclcpp.hpp>\n#include <sensor_msgs/msg/laser_scan.hpp>\n\
        class Driver : public rclcpp::Node {\n public:\n  Driver() : Node(\"driver\") {\n    \
        a_ = create_subscription<sensor_msgs::msg::LaserScan>(\"scan\", rclcpp::SensorDataQoS(), [](sensor_msgs::msg::LaserScan::SharedPtr) {});\n    \
        b_ = create_subscription<sensor_msgs::msg::LaserScan>(\"scan_raw\", 10, [](sensor_msgs::msg::LaserScan::SharedPtr) {});\n  }\n  \
        rclcpp::Subscription<sensor_msgs::msg::LaserScan>::SharedPtr a_, b_;\n};\n";
    const CAM_LAUNCH: &str = "from launch import LaunchDescription\n\
        from launch.actions import DeclareLaunchArgument\n\
        from launch_ros.actions import Node\n\
        def generate_launch_description():\n    return LaunchDescription([\n        \
        DeclareLaunchArgument('use_sim_time', default_value='false'),\n        \
        Node(package='cam', executable='driver', name='driver', parameters=[{'scan_rate': 0, 'max_rate': 5}]),\n    ])\n";

    #[test]
    fn qos_range_launch_argument_and_file_checks() {
        let toml = r#"
[[custom_rules]]
id = "scan-qos"
topic_qos = '^/scan'
reliability = "best_effort"

[[custom_rules]]
id = "rate"
param_range = '_rate$'
min = 1
max = 100

[[custom_rules]]
id = "sim-arg"
launch_requires_arg = "use_sim_time"

[[custom_rules]]
id = "readme"
package_requires_file = "README.md"
"#;
        let got = run(
            &[
                ("cam/package.xml", CAM_PKG),
                ("cam/CMakeLists.txt", CAM_CMAKE),
                ("cam/src/driver.cpp", CAM_CPP),
                ("cam/README.md", "# cam\n"),
                ("cam/launch/cam.launch.py", CAM_LAUNCH),
                (
                    "cam/config/rates.yaml",
                    "x:\n  ros__parameters:\n    loop_rate: 500\n",
                ),
                ("p/package.xml", PKG),
                ("p/launch/x.launch.py", LAUNCH),
            ],
            toml,
        );
        assert_eq!(
            got,
            [
                "cam/config/rates.yaml:3:16 warning rate: `loop_rate` is 500, outside the allowed range",
                "cam/launch/cam.launch.py:7:76 warning rate: `scan_rate` is 0, outside the allowed range",
                "cam/src/driver.cpp:7:10 warning scan-qos: `/driver` uses reliable QoS on `/scan_raw`",
                "p/launch/x.launch.py:1:1 warning sim-arg: launch file does not declare the argument `use_sim_time`",
                "p/package.xml:1:1 warning readme: package `p` has no `README.md`",
            ]
        );
    }

    #[test]
    fn paths_packages_and_executables_narrow_a_rule() {
        let toml = r#"
[[custom_rules]]
id = "sim-time"
node_requires_param = "use_sim_time"
executables = ["listener"]

[[custom_rules]]
id = "todo"
pattern = "TODO"
paths = ["**/launch/**"]
packages = ["p"]
"#;
        let launch = format!("{LAUNCH}# TODO here\n");
        let got = run(
            &[
                ("p/package.xml", PKG),
                ("p/launch/x.launch.py", &launch),
                ("p/config/a.yaml", "# TODO not in launch/\n"),
                (
                    "q/package.xml",
                    &PKG.replace("<name>p</name>", "<name>q</name>"),
                ),
                ("q/launch/y.launch.py", "# TODO other package\n"),
            ],
            toml,
        );
        assert_eq!(
            got,
            [
                "p/launch/x.launch.py:6:9 warning sim-time: node `/listener` does not set `use_sim_time`",
                "p/launch/x.launch.py:8:3 warning todo: `TODO` matches a forbidden pattern",
            ]
        );
    }

    #[test]
    fn pattern_rules_can_fix_their_matches() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("p/config")).unwrap();
        std::fs::write(d.path().join("p/package.xml"), PKG).unwrap();
        std::fs::write(
            d.path().join("p/config/a.yaml"),
            "n:\n  ros__parameters:\n    host: 10.0.0.7\n",
        )
        .unwrap();
        let toml = r#"
[[custom_rules]]
id = "no-ip"
pattern = '(\d+)\.\d+\.\d+\.(\d+)'
replace = "127.0.0.$2"
autofix = true
"#;
        let config = Config::from_raw(toml::from_str(toml).unwrap(), None).unwrap();
        let a = analyze(d.path(), &config, &Options::default());
        let w: Vec<_> = a.diagnostics.iter().filter(|x| x.rule == "W004").collect();
        assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
        let fix = w[0].fix.as_ref().expect("fix attached");
        assert_eq!(fix.safety, crate::diag::FixSafety::Safe);
        assert_eq!(fix.edits[0].replacement, "127.0.0.7");
        assert_eq!(fix.description, "Replace `10.0.0.7` with `127.0.0.7`");
        // Without `autofix` the fix is only suggested.
        let toml = toml.replace("autofix = true\n", "");
        let config = Config::from_raw(toml::from_str(&toml).unwrap(), None).unwrap();
        let a = analyze(d.path(), &config, &Options::default());
        let w = a.diagnostics.iter().find(|x| x.rule == "W004").unwrap();
        assert_eq!(
            w.fix.as_ref().unwrap().safety,
            crate::diag::FixSafety::Suggestion
        );
    }
}
