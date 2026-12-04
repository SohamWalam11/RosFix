//! `[[custom_rules]]` in rosfix.toml: simple team rules without writing a plugin.
//!
//! Each rule has an id, a message and exactly one check: a regular expression over file
//! text, a parameter every launched node must set (or must not set), a naming pattern for
//! topics or nodes, or a dependency every package must declare. Findings are W004, with
//! the message prefixed by the rule's id.

use super::{Agent, Context, ALL_INPUTS};
use crate::config::{CustomCheck, CustomRule};
use crate::diag::Diagnostic;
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
            let mut report = |loc: Loc, vars: &[(&str, &str)]| {
                // A launch file included by two roots yields the same site twice.
                if seen.insert((loc.file, loc.start)) {
                    out.push(diagnostic(rule, loc, vars));
                }
            };
            check(cx, rule, &mut report);
        }
    }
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
type Report<'r> = dyn FnMut(Loc, &[(&str, &str)]) + 'r;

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
    match &rule.check {
        CustomCheck::Pattern {
            regex,
            kinds,
            allow,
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
                for m in regex.find_iter(&f.text) {
                    if allow.iter().any(|a| a.is_match(m.as_str())) {
                        continue;
                    }
                    report(Loc::new(id, m.start(), m.end()), &[("match", m.as_str())]);
                }
            }
        }
        CustomCheck::NodeRequiresParam(param) => {
            for n in roots().flat_map(|r| &r.nodes) {
                if !n.params.iter().any(|p| &p.name == param) {
                    let who = node_label(n);
                    report(n.decl.loc, &[("node", &who), ("param", param)]);
                }
            }
        }
        CustomCheck::NodeForbidsParam { name, value } => {
            for n in roots().flat_map(|r| &r.nodes) {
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
                );
            }
        }
        CustomCheck::TopicName(regex) => {
            for n in roots().flat_map(|r| &r.nodes) {
                let (endpoints, _) = instance_endpoints(ix, n);
                for e in endpoints {
                    if e.kind.is_topic() && !regex.is_match(&e.name) {
                        report(e.loc, &[("topic", &e.name), ("node", &node_label(n))]);
                    }
                }
            }
        }
        CustomCheck::NodeName(regex) => {
            for n in roots().flat_map(|r| &r.nodes) {
                // Unnamed nodes have no name to check.
                if let Some(name) = &n.name {
                    if !regex.is_match(name) {
                        report(n.decl.loc, &[("node", name)]);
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
                    );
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
        ] {
            let raw: RawConfig = toml::from_str(bad).unwrap();
            assert!(Config::from_raw(raw, None).is_err(), "{bad}");
        }
    }
}
