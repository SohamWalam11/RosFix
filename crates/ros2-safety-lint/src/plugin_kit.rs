//! Plugin authoring: `rosfix plugin new` (a project from a working template),
//! `rosfix plugin build`, and `rosfix plugin test` (run a plugin on fixture workspaces and
//! check what it reports against `# expect:` markers or a recorded `expected.txt`).

use std::path::{Path, PathBuf};

/// Language of a new plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    /// A `wasm32-wasip1` program on the `rosfix-plugin` crate.
    Rust,
    /// A rule file run on rosfix's Python runtime (or built into a component).
    Python,
    /// JavaScript, bundled with esbuild into a component with jco (componentize-js).
    Js,
}

/// Where the template gets the SDK from.
#[derive(Debug, Clone)]
pub enum Sdk {
    /// crates.io / PyPI / npm.
    Published,
    /// A local checkout of `crates/rosfix-plugin` (or `sdk/python`, `sdk/js`).
    Path(PathBuf),
}

/// What the template's starter rule looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// Launched nodes (the launch graph).
    Graph,
    /// File text.
    Text,
    /// Parsed parameter files (`include = ["params"]`).
    Params,
    /// Parsed package manifests (`include = ["manifests"]`).
    Manifest,
}

impl Template {
    pub const NAMES: [&'static str; 4] = ["graph", "text", "params", "manifest"];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "graph" => Some(Template::Graph),
            "text" => Some(Template::Text),
            "params" => Some(Template::Params),
            "manifest" => Some(Template::Manifest),
            _ => None,
        }
    }
}

/// The parts of a template that depend on its starter rule.
struct Starter {
    rule: &'static str,
    summary: &'static str,
    /// `include = [...]` the plugin needs, if any.
    include: Option<&'static str>,
    rust_use: &'static str,
    rust_body: &'static str,
    rust_test: &'static str,
    py_import: &'static str,
    py_body: &'static str,
    py_test: &'static str,
    js_import: &'static str,
    js_body: &'static str,
    js_test: &'static str,
    /// Fixture files besides package.xml, with `expect:` markers.
    fixture: &'static [(&'static str, &'static str)],
    /// Whether the fixture's package.xml carries the expected finding.
    manifest_expects: bool,
}

fn starter(t: Template) -> Starter {
    match t {
        Template::Graph => Starter {
            rule: "node-unnamed",
            summary: "Every node a launch file starts has an explicit name",
            include: None,
            rust_use: "use rosfix_plugin::{Finding, Input, NodeKind, Plugin, RuleInfo};",
            rust_body: r#"    input
        .graph
        .nodes()
        .filter(|n| n.name.is_none() && n.kind != NodeKind::Container)
        .map(|n| {
            Finding::on(
                &n.declared_at,
                RULE,
                format!(
                    "node `{}` is launched without an explicit name",
                    n.executable.as_deref().unwrap_or("?")
                ),
            )
            .help("set name='...' so two launches of the same executable cannot collide")
        })
        .collect()"#,
            rust_test: r#"        let out = InputBuilder::new()
            .node(NodeSpec::new("demo", "talker"))
            .node(NodeSpec::new("demo", "listener").name("listener"))
            .output(&plugin(), rule);
        assert_eq!(
            summary(&out.findings),
            ["pkg/launch/test.launch.py:1:1 node-unnamed"]
        );
        assert_eq!(out.rules[0].id, RULE);"#,
            py_import: "from rosfix_plugin import Finding, NodeKind, RuleInfo",
            py_body: r#"    return [
        Finding.on(node.declared_at, RULE,
                   f"node `{node.executable or '?'}` is launched without an explicit name")
        .help("set name='...' so two launches of the same executable cannot collide")
        for node in input.graph.nodes()
        if node.name is None and node.kind != NodeKind.CONTAINER
    ]"#,
            py_test: r#"    findings = (
        InputBuilder()
        .node(NodeSpec("demo", "talker"))
        .node(NodeSpec("demo", "listener").name("listener"))
        .check(rule)
    )
    assert summary(findings) == ["pkg/launch/test.launch.py:1:1 node-unnamed"]"#,
            js_import: r#"import { Finding, nodes, ruleInfo } from "rosfix-plugin";"#,
            js_body: r#"  return nodes(input)
    .filter((n) => n.name == null && n.kind !== "container")
    .map((n) =>
      Finding.on(n.declared_at, RULE, `node \`${n.executable}\` is launched without an explicit name`)
        .help("set name='...' so two launches of the same executable cannot collide"),
    );"#,
            js_test: r#"  const findings = new InputBuilder()
    .node(new NodeSpec("demo", "talker"))
    .node(new NodeSpec("demo", "listener").name("listener"))
    .check(rule);
  assert.deepEqual(summary(findings), ["pkg/launch/test.launch.py:1:1 node-unnamed"]);"#,
            fixture: &[(
                "pkg/launch/demo.launch.py",
                "from launch import LaunchDescription
from launch_ros.actions import Node


def generate_launch_description():
    return LaunchDescription([
        Node(package='demo', executable='talker'),  # expect: node-unnamed
        Node(package='demo', executable='listener', name='listener'),
    ])
",
            )],
            manifest_expects: false,
        },
        Template::Text => Starter {
            rule: "todo-left",
            summary: "No unresolved TODO in launch or parameter files",
            include: None,
            rust_use: "use rosfix_plugin::{FileKind, Finding, Input, Plugin, RuleInfo};",
            rust_body: r#"    const KINDS: &[FileKind] = &[
        FileKind::LaunchPy,
        FileKind::LaunchXml,
        FileKind::LaunchYaml,
        FileKind::ParamYaml,
    ];
    input
        .files
        .iter()
        .filter(|f| KINDS.contains(&f.kind))
        .flat_map(|f| f.find("TODO"))
        .map(|at| {
            Finding::on(&at, RULE, "unresolved TODO in a launch or parameter file")
                .help("resolve it, or track it in an issue instead")
        })
        .collect()"#,
            rust_test: r#"        let findings = InputBuilder::new()
            .file("p/launch/a.launch.py", FileKind::LaunchPy, "x = 1\n# TODO: real rate\n")
            .file("p/src/n.cpp", FileKind::Cpp, "// TODO: not checked\n")
            .check(rule);
        assert_eq!(summary(&findings), ["p/launch/a.launch.py:2:3 todo-left"]);"#,
            py_import: "from rosfix_plugin import FileKind, Finding, RuleInfo",
            py_body: r#"    kinds = {FileKind.LAUNCH_PY, FileKind.LAUNCH_XML, FileKind.LAUNCH_YAML, FileKind.PARAM_YAML}
    return [
        Finding.on(at, RULE, "unresolved TODO in a launch or parameter file")
        .help("resolve it, or track it in an issue instead")
        for f in input.files
        if f.kind in kinds
        for at in f.find("TODO")
    ]"#,
            py_test: r#"    findings = (
        InputBuilder()
        .file("p/launch/a.launch.py", "launch_py", "x = 1\n# TODO: real rate\n")
        .file("p/src/n.cpp", "cpp", "// TODO: not checked\n")
        .check(rule)
    )
    assert summary(findings) == ["p/launch/a.launch.py:2:3 todo-left"]"#,
            js_import: r#"import { Finding, find, ruleInfo } from "rosfix-plugin";"#,
            js_body: r#"  const kinds = ["launch_py", "launch_xml", "launch_yaml", "param_yaml"];
  return input.files
    .filter((f) => kinds.includes(f.kind))
    .flatMap((f) => find(f, "TODO"))
    .map((at) =>
      Finding.on(at, RULE, "unresolved TODO in a launch or parameter file")
        .help("resolve it, or track it in an issue instead"),
    );"#,
            js_test: r#"  const findings = new InputBuilder()
    .file("p/launch/a.launch.py", "launch_py", "x = 1\n# TODO: real rate\n")
    .file("p/src/n.cpp", "cpp", "// TODO: not checked\n")
    .check(rule);
  assert.deepEqual(summary(findings), ["p/launch/a.launch.py:2:3 todo-left"]);"#,
            fixture: &[(
                "pkg/launch/demo.launch.py",
                "from launch import LaunchDescription
from launch_ros.actions import Node


def generate_launch_description():
    # TODO: use the robot's real rate  # expect: todo-left
    return LaunchDescription([
        Node(package='demo', executable='talker', name='talker'),
    ])
",
            )],
            manifest_expects: false,
        },
        Template::Params => Starter {
            rule: "rate-positive",
            summary: "Rates and frequencies in parameter files are positive",
            include: Some("params"),
            rust_use: "use rosfix_plugin::{Finding, Input, Plugin, RuleInfo};",
            rust_body: r#"    input
        .params
        .iter()
        .flat_map(|f| &f.sections)
        .flat_map(|s| &s.params)
        .filter(|p| p.name.ends_with("rate") || p.name.ends_with("frequency"))
        .filter(|p| p.value.as_f64().is_some_and(|v| v <= 0.0))
        .map(|p| {
            Finding::on(
                &p.at,
                RULE,
                format!("`{}` is {}, but a rate must be positive", p.name, p.value),
            )
        })
        .collect()"#,
            rust_test: r#"        use rosfix_plugin::{At, Param, ParamFile, ParamSection};
        let at = |line| At::new("p/config/a.yaml", line, 11);
        let param = |name: &str, value: i64, line| Param {
            name: name.into(),
            value: value.into(),
            raw: None,
            at: at(line),
        };
        let findings = InputBuilder::new()
            .params_file(ParamFile {
                path: "p/config/a.yaml".into(),
                sections: vec![ParamSection {
                    node: "driver".into(),
                    at: at(1),
                    params: vec![param("publish_rate", 0, 3), param("max_speed", 0, 4)],
                }],
            })
            .check(rule);
        assert_eq!(summary(&findings), ["p/config/a.yaml:3:11 rate-positive"]);"#,
            py_import: "from rosfix_plugin import Finding, RuleInfo",
            py_body: r#"    def is_rate(p):
        return p.name.endswith("rate") or p.name.endswith("frequency")

    def non_positive(v):
        return isinstance(v, (int, float)) and not isinstance(v, bool) and v <= 0

    return [
        Finding.on(p.at, RULE, f"`{p.name}` is {p.value}, but a rate must be positive")
        for f in input.params
        for s in f.sections
        for p in s.params
        if is_rate(p) and non_positive(p.value)
    ]"#,
            py_test: r#"    def at(line):
        return {"path": "p/config/a.yaml", "line": line, "column": 11}

    params = [{"path": "p/config/a.yaml", "sections": [{"node": "driver", "at": at(1), "params": [
        {"name": "publish_rate", "value": 0, "raw": None, "at": at(3)},
        {"name": "max_speed", "value": 0, "raw": None, "at": at(4)},
    ]}]}]
    findings = InputBuilder().extra("params", params).check(rule)
    assert summary(findings) == ["p/config/a.yaml:3:11 rate-positive"]"#,
            js_import: r#"import { Finding, ruleInfo } from "rosfix-plugin";"#,
            js_body: r#"  const isRate = (p) => p.name.endsWith("rate") || p.name.endsWith("frequency");
  return (input.params ?? [])
    .flatMap((f) => f.sections)
    .flatMap((s) => s.params)
    .filter((p) => isRate(p) && typeof p.value === "number" && p.value <= 0)
    .map((p) => Finding.on(p.at, RULE, `\`${p.name}\` is ${p.value}, but a rate must be positive`));"#,
            js_test: r#"  const at = (line) => ({ path: "p/config/a.yaml", line, column: 11 });
  const params = [{ path: "p/config/a.yaml", sections: [{ node: "driver", at: at(1), params: [
    { name: "publish_rate", value: 0, raw: null, at: at(3) },
    { name: "max_speed", value: 0, raw: null, at: at(4) },
  ] }] }];
  const findings = new InputBuilder().extra("params", params).check(rule);
  assert.deepEqual(summary(findings), ["p/config/a.yaml:3:11 rate-positive"]);"#,
            fixture: &[(
                "pkg/config/params.yaml",
                "driver:
  ros__parameters:
    publish_rate: 0  # expect: rate-positive
    frequency: 10.0
",
            )],
            manifest_expects: false,
        },
        Template::Manifest => Starter {
            rule: "lint-depend",
            summary: "C++ packages run the ament linters",
            include: Some("manifests"),
            rust_use: "use rosfix_plugin::{BuildType, Finding, Input, Plugin, RuleInfo};",
            rust_body: r#"    input
        .manifests
        .iter()
        .filter(|m| m.build_type == BuildType::AmentCmake && !m.depends_on("ament_lint_auto"))
        .map(|m| {
            Finding::new(
                &m.path,
                RULE,
                format!("package `{}` does not run the ament linters", m.name),
            )
            .at(1, 1)
            .help("add <test_depend>ament_lint_auto</test_depend> and call ament_lint_auto_find_test_dependencies()")
        })
        .collect()"#,
            rust_test: r#"        use rosfix_plugin::Manifest;
        let manifest = |name: &str, build_type| Manifest {
            path: format!("{name}/package.xml"),
            name: name.into(),
            dir: name.into(),
            build_type,
            depends: Vec::new(),
        };
        let findings = InputBuilder::new()
            .manifest(manifest("cam", BuildType::AmentCmake))
            .manifest(manifest("tools", BuildType::AmentPython))
            .check(rule);
        assert_eq!(summary(&findings), ["cam/package.xml:1:1 lint-depend"]);"#,
            py_import: "from rosfix_plugin import BuildType, Finding, RuleInfo",
            py_body: r#"    return [
        Finding(m.path, RULE, f"package `{m.name}` does not run the ament linters")
        .at(1, 1)
        .help("add <test_depend>ament_lint_auto</test_depend> and call "
              "ament_lint_auto_find_test_dependencies()")
        for m in input.manifests
        if m.build_type == BuildType.AMENT_CMAKE
        and not any(d.name == "ament_lint_auto" for d in m.depends)
    ]"#,
            py_test: r#"    def manifest(name, build_type):
        return {"path": f"{name}/package.xml", "name": name, "dir": name,
                "build_type": build_type, "depends": []}

    findings = (
        InputBuilder()
        .extra("manifests", [manifest("cam", "ament_cmake"), manifest("tools", "ament_python")])
        .check(rule)
    )
    assert summary(findings) == ["cam/package.xml:1:1 lint-depend"]"#,
            js_import: r#"import { Finding, ruleInfo } from "rosfix-plugin";"#,
            js_body: r#"  return (input.manifests ?? [])
    .filter((m) => m.build_type === "ament_cmake")
    .filter((m) => !m.depends.some((d) => d.name === "ament_lint_auto"))
    .map((m) =>
      new Finding(m.path, RULE, `package \`${m.name}\` does not run the ament linters`)
        .at(1, 1)
        .help("add <test_depend>ament_lint_auto</test_depend> and call ament_lint_auto_find_test_dependencies()"),
    );"#,
            js_test: r#"  const manifest = (name, build_type) =>
    ({ path: `${name}/package.xml`, name, dir: name, build_type, depends: [] });
  const findings = new InputBuilder()
    .extra("manifests", [manifest("cam", "ament_cmake"), manifest("tools", "ament_python")])
    .check(rule);
  assert.deepEqual(summary(findings), ["cam/package.xml:1:1 lint-depend"]);"#,
            fixture: &[],
            manifest_expects: true,
        },
    }
}

fn fixture_manifest(expects: Option<&str>) -> String {
    let marker = expects.map_or(String::new(), |r| format!("<!-- expect: {r} -->"));
    format!(
        "<?xml version=\"1.0\"?>{marker}
<package format=\"3\">
  <name>demo</name>
  <version>0.0.1</version>
  <description>Fixture package for the plugin's tests.</description>
  <maintainer email=\"dev@example.com\">dev</maintainer>
  <license>Apache-2.0</license>
  <buildtool_depend>ament_cmake</buildtool_depend>
  <depend>rclcpp</depend>
  <export><build_type>ament_cmake</build_type></export>
</package>
"
    )
}

const RUST_MAIN: &str = r#"//! __NAME__: a rosfix rule plugin, built on the `rosfix-plugin` SDK.
//!
//! Replace `rule` with your own check; `cargo test` runs it on the host, and
//! `rosfix plugin test . tests/fixture` runs it in the real sandbox.

__USE__
use std::process::ExitCode;

const RULE: &str = "__RULE__";

fn plugin() -> Plugin {
    Plugin::new().rule(RuleInfo::new(RULE, "__SUMMARY__"))
}

fn main() -> ExitCode {
    plugin().run(rule)
}

fn rule(input: &Input) -> Vec<Finding> {
__BODY__
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosfix_plugin::testing::*;

    #[test]
    fn reports_what_it_should() {
__TEST__
    }
}
"#;

const RUST_CARGO: &str = r#"[package]
name = "__NAME__"
version = "0.1.0"
edition = "2021"
publish = false

# Built on its own, not as part of an enclosing workspace.
[workspace]

[dependencies]
rosfix-plugin = __SDK__

[profile.release]
opt-level = "s"
lto = true
strip = true
"#;

const RUST_README: &str = r#"# __NAME__

A [rosfix](https://crates.io/crates/rosfix) rule plugin: __SUMMARY_LC__.

```text
cargo test                              # unit tests, on the host
rosfix plugin build                     # -> target/wasm32-wasip1/release/__NAME__.wasm
rosfix plugin test . tests/fixture      # build, then run it on the fixture in the sandbox
rosfix plugin test . tests/fixture --watch
```

`tests/fixture` is a small workspace. A comment `# expect: <rule>` (or `// expect:`,
`<!-- expect: -->`) marks each line where the plugin must report that rule; any other
finding fails the test. `rosfix plugin input tests/fixture` prints the JSON the plugin
receives.

Use it in a workspace:

```text
rosfix plugin add path/to/__NAME__.wasm
```

or by hand, in rosfix.toml:

```toml
[[plugins]]
path = "tools/__NAME__.wasm"__INCLUDE_TOML__
```
"#;

const PY_RULE: &str = r#""""__NAME__: a rosfix rule plugin in Python.

rosfix runs this file directly on its Python runtime: it must define `rule(input)`, and
may define `RULES`. Tests: `python -m pytest tests`.
"""

__IMPORT__

RULE = "__RULE__"

RULES = [RuleInfo(RULE, "__SUMMARY__")]


def rule(input):
__BODY__
"#;

const PY_APP: &str = r#""""Entry point when building __NAME__ into a standalone component with componentize-py
(`rosfix plugin build`). Not needed to run rule.py on rosfix's Python runtime."""

from rosfix_plugin import run
from wit_world import exports

from rule import RULES, rule


class Run(exports.Run):
    def run(self) -> None:
        code = run(rule, rules=RULES)
        if code != 0:
            raise SystemExit(code)
"#;

const PY_TEST: &str = r#"import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from rosfix_plugin.testing import InputBuilder, NodeSpec, summary  # noqa: E402,F401

from rule import rule  # noqa: E402


def test_reports_what_it_should():
__TEST__
"#;

const PY_README: &str = r#"# __NAME__

A [rosfix](https://crates.io/crates/rosfix) rule plugin in Python: __SUMMARY_LC__. The
rule is `rule.py`; rosfix runs it directly on its Python runtime.

```text
python -m venv .venv
.venv/bin/pip install pytest __PIP__   # Windows: .venv\Scripts\pip
.venv/bin/python -m pytest tests
rosfix plugin install-runtime          # once: downloads rosfix's Python runtime
rosfix plugin test rule.py tests/fixture
rosfix plugin test rule.py tests/fixture --watch
```

`tests/fixture` is a small workspace. A comment `# expect: <rule>` (or `// expect:`,
`<!-- expect: -->`) marks each line where the plugin must report that rule; any other
finding fails the test. `rosfix plugin input tests/fixture` prints the JSON the plugin
receives.

Use it in a workspace:

```text
rosfix plugin add path/to/rule.py --name __NAME__
```

or by hand, in rosfix.toml:

```toml
[[plugins]]
path = "tools/__NAME__.py"__INCLUDE_TOML__
```

To ship a standalone component instead (no runtime download for your users, about 19 MB),
`rosfix plugin build` runs componentize-py with `app.py` and `wit/`.
"#;

const JS_RULE: &str = r#"// __NAME__: a rosfix rule plugin in JavaScript.
//
// Replace `rule` with your own check. `npm test` runs it on the host;
// `rosfix plugin test . tests/fixture` builds the component and runs it in the sandbox.

__IMPORT__

const RULE = "__RULE__";

export const RULES = [ruleInfo(RULE, "__SUMMARY__")];

/** @param {import("rosfix-plugin").Input} input */
export function rule(input) {
__BODY__
}
"#;

const JS_APP: &str = r#"// The component's entry point: `wasi:cli/run`, reading the input from stdin.
import { runner } from "rosfix-plugin/wasi";
import { RULES, rule } from "./rule.js";

export const run = runner(rule, RULES);
"#;

const JS_TEST: &str = r#"import assert from "node:assert/strict";
import { test } from "node:test";
import { InputBuilder, NodeSpec, summary } from "rosfix-plugin/testing";
import { rule } from "../rule.js";

test("reports what it should", () => {
__TEST__
});
"#;

const JS_PACKAGE: &str = r#"{
  "name": "__NAME__",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "test": "node --test",
    "build": "esbuild app.js --bundle --format=esm --external:wasi:* --outfile=dist/bundle.js && jco componentize dist/bundle.js --wit wit -n plugin -d http -d fetch-event -o __NAME__.wasm"
  },
  "dependencies": {
    "rosfix-plugin": __SDK__
  },
  "devDependencies": {
    "@bytecodealliance/componentize-js": "^0.19.3",
    "@bytecodealliance/jco": "^1.43.0",
    "esbuild": "^0.25.0"
  }
}
"#;

const JS_README: &str = r#"# __NAME__

A [rosfix](https://crates.io/crates/rosfix) rule plugin in JavaScript: __SUMMARY_LC__. The
rule is `rule.js`; `app.js` makes it a WASI component.

```text
npm install
npm test                                # unit tests, on the host (node --test)
rosfix plugin build                     # -> __NAME__.wasm (esbuild, then jco componentize)
rosfix plugin test . tests/fixture      # build, then run it on the fixture in the sandbox
```

`tests/fixture` is a small workspace. A comment `# expect: <rule>` (or `// expect:`,
`<!-- expect: -->`) marks each line where the plugin must report that rule; any other
finding fails the test. `rosfix plugin input tests/fixture` prints the JSON the plugin
receives.

The component embeds a JavaScript engine (about 12 MB). Its first run compiles it, which
takes a while; rosfix caches the compiled code afterwards. For TypeScript, write
`rule.ts` and import it from `app.js` as `./rule.ts`: esbuild strips the types.

Use it in a workspace:

```text
rosfix plugin add path/to/__NAME__.wasm
```

or by hand, in rosfix.toml:

```toml
[[plugins]]
path = "tools/__NAME__.wasm"__INCLUDE_TOML__
```
"#;

const JS_WORLD: &str = "package rosfix:plugin;

world plugin {
  import wasi:cli/stdin@0.2.12;
  import wasi:cli/stdout@0.2.12;
  import wasi:cli/stderr@0.2.12;
  export wasi:cli/run@0.2.12;
}
";

const PY_WIT: &[(&str, &str)] = &[
    (
        "wit/world.wit",
        include_str!("plugin_kit/python/wit/world.wit"),
    ),
    (
        "wit/deps/cli.wit",
        include_str!("plugin_kit/python/wit/deps/cli.wit"),
    ),
    (
        "wit/deps/clocks.wit",
        include_str!("plugin_kit/python/wit/deps/clocks.wit"),
    ),
    (
        "wit/deps/filesystem.wit",
        include_str!("plugin_kit/python/wit/deps/filesystem.wit"),
    ),
    (
        "wit/deps/io.wit",
        include_str!("plugin_kit/python/wit/deps/io.wit"),
    ),
    (
        "wit/deps/random.wit",
        include_str!("plugin_kit/python/wit/deps/random.wit"),
    ),
    (
        "wit/deps/sockets.wit",
        include_str!("plugin_kit/python/wit/deps/sockets.wit"),
    ),
];

/// The files of a new plugin, as (relative path, text).
pub fn template(
    name: &str,
    lang: Lang,
    tmpl: Template,
    sdk: &Sdk,
) -> Result<Vec<(String, String)>, String> {
    if name.is_empty()
        || name.len() > 64
        || !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
    {
        return Err(format!(
            "plugin name `{name}` must start with a-z and hold only a-z, 0-9, `_` and `-` (at most 64)"
        ));
    }
    let s = starter(tmpl);
    let include_toml = s
        .include
        .map_or(String::new(), |i| format!("\ninclude = [\"{i}\"]"));
    let summary_lc = {
        let mut c = s.summary.chars();
        c.next()
            .map(|f| f.to_lowercase().collect::<String>() + c.as_str())
            .unwrap_or_default()
    };
    // Cargo keeps `-` in binary names, so the module is `<name>.wasm` in both languages.
    let fill = |t: &str| {
        t.replace("__NAME__", name)
            .replace("__RULE__", s.rule)
            .replace("__SUMMARY_LC__", &summary_lc)
            .replace("__SUMMARY__", s.summary)
            .replace("__INCLUDE_TOML__", &include_toml)
    };
    let mut files: Vec<(String, String)> = s
        .fixture
        .iter()
        .map(|(p, t)| (format!("tests/fixture/{p}"), (*t).to_string()))
        .collect();
    files.push((
        "tests/fixture/pkg/package.xml".into(),
        fixture_manifest(s.manifest_expects.then_some(s.rule)),
    ));
    if let Some(i) = s.include {
        files.push((
            "tests/fixture/rosfix.toml".into(),
            format!(
                "# Settings for the plugin under test; `rosfix plugin test` sets its path.\n\
                 [[plugins]]\npath = \"set-by-plugin-test\"\ninclude = [\"{i}\"]\n"
            ),
        ));
    }
    match lang {
        Lang::Rust => {
            let dep = match sdk {
                Sdk::Published => "\"0.1\"".to_string(),
                Sdk::Path(p) => format!("{{ path = {} }}", toml_string(p)),
            };
            let main = fill(RUST_MAIN)
                .replace("__USE__", s.rust_use)
                .replace("__BODY__", s.rust_body)
                .replace("__TEST__", s.rust_test);
            files.push((
                "Cargo.toml".into(),
                fill(RUST_CARGO).replace("__SDK__", &dep),
            ));
            files.push(("src/main.rs".into(), main));
            files.push(("README.md".into(), fill(RUST_README)));
            files.push((".gitignore".into(), "/target\n".into()));
        }
        Lang::Python => {
            let pip = match sdk {
                Sdk::Published => "rosfix-plugin".to_string(),
                Sdk::Path(p) => format!("-e {}", p.display().to_string().replace('\\', "/")),
            };
            files.push((
                "rule.py".into(),
                fill(PY_RULE)
                    .replace("__IMPORT__", s.py_import)
                    .replace("__BODY__", s.py_body),
            ));
            files.push(("app.py".into(), fill(PY_APP)));
            files.push((
                "tests/test_rule.py".into(),
                PY_TEST.replace("__TEST__", s.py_test),
            ));
            files.push(("README.md".into(), fill(PY_README).replace("__PIP__", &pip)));
            files.push((".gitignore".into(), ".venv/\n__pycache__/\n*.wasm\n".into()));
            for (path, text) in PY_WIT {
                files.push(((*path).into(), (*text).into()));
            }
        }
        Lang::Js => {
            let dep = match sdk {
                Sdk::Published => "\"^0.1.0\"".to_string(),
                Sdk::Path(p) => serde_json::Value::String(format!(
                    "file:{}",
                    p.display().to_string().replace('\\', "/")
                ))
                .to_string(),
            };
            files.push((
                "rule.js".into(),
                fill(JS_RULE)
                    .replace("__IMPORT__", s.js_import)
                    .replace("__BODY__", s.js_body),
            ));
            files.push(("app.js".into(), JS_APP.into()));
            files.push((
                "test/rule.test.js".into(),
                JS_TEST.replace("__TEST__", s.js_test),
            ));
            files.push((
                "package.json".into(),
                fill(JS_PACKAGE).replace("__SDK__", &dep),
            ));
            files.push(("README.md".into(), fill(JS_README)));
            files.push((".gitignore".into(), "node_modules/\ndist/\n*.wasm\n".into()));
            files.push(("wit/world.wit".into(), JS_WORLD.into()));
            for (path, text) in PY_WIT.iter().filter(|(p, _)| p.starts_with("wit/deps/")) {
                files.push(((*path).into(), (*text).into()));
            }
        }
    }
    Ok(files)
}

/// Writes a new plugin into `dir`, which must not exist or be empty.
pub fn create(
    dir: &Path,
    name: &str,
    lang: Lang,
    tmpl: Template,
    sdk: &Sdk,
) -> Result<Vec<String>, String> {
    let files = template(name, lang, tmpl, sdk)?;
    if dir.exists()
        && std::fs::read_dir(dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .next()
            .is_some()
    {
        return Err(format!("{} exists and is not empty", dir.display()));
    }
    for (rel, text) in &files {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(files.into_iter().map(|(rel, _)| rel).collect())
}

fn toml_string(p: &Path) -> String {
    let s = p.display().to_string().replace('\\', "/");
    toml::Value::String(s).to_string()
}

/// SHA-256 of `bytes`, lowercase hex.
#[cfg(feature = "plugins")]
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ------------------------------------------------------------------------------ build

/// What `rosfix plugin build` / `test` run for a plugin project directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Project {
    /// A Rust crate (Cargo.toml).
    Rust,
    /// A Python plugin from the template (`rule.py`).
    Python,
    /// A JavaScript plugin from the template (`package.json` and `app.js`).
    Js,
}

pub fn project_kind(dir: &Path) -> Result<Project, String> {
    if dir.join("Cargo.toml").is_file() {
        Ok(Project::Rust)
    } else if dir.join("rule.py").is_file() {
        Ok(Project::Python)
    } else if dir.join("package.json").is_file() && dir.join("app.js").is_file() {
        Ok(Project::Js)
    } else {
        Err(format!(
            "{} is not a plugin project (no Cargo.toml, rule.py, or package.json with app.js)",
            dir.display()
        ))
    }
}

/// The module to test for a plugin given as a project directory: the freshly built
/// `.wasm` for Rust, `rule.py` itself for Python (run on the Python runtime).
pub fn module_for_test(dir: &Path) -> Result<PathBuf, String> {
    match project_kind(dir)? {
        Project::Rust => build_rust(dir),
        Project::Python => Ok(dir.join("rule.py")),
        Project::Js => build_js(dir),
    }
}

/// Builds the plugin project in `dir` and returns the module it produced: a Rust crate
/// for `wasm32-wasip1`, a Python plugin into a standalone component with componentize-py,
/// a JavaScript plugin into a component with esbuild and jco.
pub fn build(dir: &Path) -> Result<PathBuf, String> {
    match project_kind(dir)? {
        Project::Rust => build_rust(dir),
        Project::Python => build_python(dir),
        Project::Js => build_js(dir),
    }
}

fn build_rust(dir: &Path) -> Result<PathBuf, String> {
    use std::process::{Command, Stdio};
    const TARGET: &str = "wasm32-wasip1";
    // Without rustup (a distro toolchain), cargo reports a missing target itself.
    if let Ok(out) = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .current_dir(dir)
        .output()
    {
        if out.status.success()
            && !String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|l| l.trim() == TARGET)
        {
            eprintln!("rosfix: installing the {TARGET} target (rustup target add {TARGET})");
            let ok = Command::new("rustup")
                .args(["target", "add", TARGET])
                .current_dir(dir)
                .status()
                .map_err(|e| format!("rustup: {e}"))?
                .success();
            if !ok {
                return Err(format!("`rustup target add {TARGET}` failed"));
            }
        }
    }
    let out = Command::new("cargo")
        .args([
            "build",
            "--release",
            "--target",
            TARGET,
            "--message-format=json-render-diagnostics",
        ])
        .current_dir(dir)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cargo: {e}"))?;
    if !out.status.success() {
        return Err("cargo build failed (see above)".into());
    }
    wasm_artifact(&String::from_utf8_lossy(&out.stdout))
        .ok_or_else(|| "cargo built no .wasm binary; is the crate a binary (src/main.rs)?".into())
}

/// The `.wasm` binary in cargo's JSON messages.
fn wasm_artifact(messages: &str) -> Option<PathBuf> {
    messages
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|m| m["reason"] == "compiler-artifact")
        .filter(|m| {
            m["target"]["kind"]
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k == "bin"))
        })
        .flat_map(|m| {
            m["filenames"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|f| f.as_str().map(PathBuf::from))
        })
        .find(|f| f.extension().is_some_and(|e| e == "wasm"))
}

fn build_python(dir: &Path) -> Result<PathBuf, String> {
    use std::process::Command;
    if !dir.join("app.py").is_file() || !dir.join("wit").is_dir() {
        return Err(format!(
            "{} has no app.py and wit/ to build a component from; rosfix can run rule.py directly instead",
            dir.display()
        ));
    }
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "plugin".into());
    let out = format!("{name}.wasm");
    let status = Command::new("componentize-py")
        .args(["-d", "wit", "-w", "plugin", "componentize", "-p", ".", "app", "-o", &out])
        .current_dir(dir)
        .status()
        .map_err(|e| {
            format!(
                "componentize-py: {e}; install it with `pip install componentize-py rosfix-plugin` (in the environment that has rosfix_plugin)"
            )
        })?;
    if !status.success() {
        return Err("componentize-py failed (see above)".into());
    }
    Ok(dir.join(out))
}

/// `npm`/`npx` (`.cmd` scripts on Windows, which `Command` does not find by bare name).
fn node_tool(name: &str) -> std::process::Command {
    if cfg!(windows) {
        std::process::Command::new(format!("{name}.cmd"))
    } else {
        std::process::Command::new(name)
    }
}

fn build_js(dir: &Path) -> Result<PathBuf, String> {
    let run = |tool: &str, args: &[&str]| -> Result<(), String> {
        let status = node_tool(tool)
            .args(args)
            .current_dir(dir)
            .status()
            .map_err(|e| format!("{tool}: {e}; install Node.js 18 or later"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("`{tool} {}` failed (see above)", args.join(" ")))
        }
    };
    if !dir.join("node_modules").is_dir() {
        eprintln!("rosfix: installing the project's packages (npm install)");
        run("npm", &["install", "--no-fund", "--no-audit"])?;
    }
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "plugin".into());
    let out = format!("{name}.wasm");
    run(
        "npx",
        &[
            "--no-install",
            "esbuild",
            "app.js",
            "--bundle",
            "--format=esm",
            "--external:wasi:*",
            "--outfile=dist/bundle.js",
            "--log-level=warning",
        ],
    )?;
    // StarlingMonkey's HTTP support is left out: it imports wasi:http, which the
    // sandbox does not provide.
    run(
        "npx",
        &[
            "--no-install",
            "jco",
            "componentize",
            "dist/bundle.js",
            "--wit",
            "wit",
            "-n",
            "plugin",
            "-d",
            "http",
            "-d",
            "fetch-event",
            "-o",
            &out,
        ],
    )?;
    Ok(dir.join(out))
}

// ------------------------------------------------------------------------------ test

/// The file in a fixture that holds the recorded output.
pub const EXPECTED_FILE: &str = "expected.txt";
/// Directory in a fixture with the files as the plugin's fixes should leave them.
pub const FIXED_DIR: &str = "expected.fixed";

/// One W001/W002/W003 diagnostic from a fixture run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reported {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    /// For W001, the plugin's own rule id.
    pub plugin_rule: Option<String>,
    pub message: String,
}

impl Reported {
    /// `path:line:column RULE message`, the form recorded in expected.txt.
    pub fn line(&self) -> String {
        format!(
            "{}:{}:{} {} {}",
            self.path, self.line, self.column, self.rule, self.message
        )
    }
}

/// Runs the plugin `module` (a `.wasm`, or a `.py` on the Python runtime) on the
/// workspace `fixture` and returns its W001, W002 and W003 diagnostics, sorted. The
/// fixture's rosfix.toml is used if present; its single `[[plugins]]` entry, or a new
/// one, points at `module` (and at `runtime`, when given, for a `.py`).
#[cfg(feature = "plugins")]
pub fn run_fixture(
    module: &Path,
    fixture: &Path,
    runtime: Option<&Path>,
) -> Result<Vec<Reported>, String> {
    Ok(run_fixture_with_fixes(module, fixture, runtime)?.0)
}

/// Like [`run_fixture`], plus every file the plugin's fixes change, as the fixes leave it
/// (workspace-relative path → new text). All fixes are applied, without verification, so
/// the snapshot shows exactly what the plugin proposes.
#[cfg(feature = "plugins")]
pub fn run_fixture_with_fixes(
    module: &Path,
    fixture: &Path,
    runtime: Option<&Path>,
) -> Result<(Vec<Reported>, std::collections::BTreeMap<String, String>), String> {
    let (a, _) = analyze_fixture(module, fixture, runtime)?;
    let mut edits: std::collections::BTreeMap<usize, Vec<&crate::diag::TextEdit>> =
        Default::default();
    for d in a.diagnostics.iter().filter(|d| d.rule == "W001") {
        for e in d.fix.iter().flat_map(|f| &f.edits) {
            edits.entry(e.file).or_default().push(e);
        }
    }
    let mut fixed = std::collections::BTreeMap::new();
    for (file, mut list) in edits {
        let f = a.index.file(file);
        // Back to front, so earlier offsets stay valid; overlapping edits were already
        // rejected when the findings were read.
        list.sort_by_key(|e| std::cmp::Reverse(e.start));
        let mut text = f.text.to_string();
        for e in list {
            text.replace_range(e.start..e.end, &e.replacement);
        }
        fixed.insert(f.rel_path.clone(), text);
    }
    Ok((reported(&a), fixed))
}

/// Differences between the fixed files and `FIXTURE/expected.fixed/`.
pub fn check_fixed(
    fixture: &Path,
    fixed: &std::collections::BTreeMap<String, String>,
) -> Vec<String> {
    let dir = fixture.join(FIXED_DIR);
    let mut problems = Vec::new();
    let mut snapshot = std::collections::BTreeMap::new();
    for e in walkdir::WalkDir::new(&dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
    {
        let rel = e
            .path()
            .strip_prefix(&dir)
            .unwrap_or(e.path())
            .to_string_lossy()
            .replace('\\', "/");
        snapshot.insert(rel, std::fs::read_to_string(e.path()).unwrap_or_default());
    }
    for (rel, want) in &snapshot {
        match fixed.get(rel) {
            None => problems.push(format!("fixes no longer change {rel}")),
            Some(got) if got.replace("\r\n", "\n") != want.replace("\r\n", "\n") => {
                let first = got
                    .lines()
                    .zip(want.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or_else(|| got.lines().count().min(want.lines().count()));
                problems.push(format!(
                    "fixed {rel} differs from {FIXED_DIR}/{rel} at line {}",
                    first + 1
                ));
            }
            _ => {}
        }
    }
    for rel in fixed.keys().filter(|r| !snapshot.contains_key(*r)) {
        problems.push(format!("fixes change {rel}, which is not in {FIXED_DIR}/"));
    }
    problems
}

/// Records the fixed files as `FIXTURE/expected.fixed/` (replacing what was there).
pub fn bless_fixed(
    fixture: &Path,
    fixed: &std::collections::BTreeMap<String, String>,
) -> Result<(), String> {
    let dir = fixture.join(FIXED_DIR);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    for (rel, text) in fixed {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}

/// The plugin's findings, failures and log lines in an analysis, sorted.
#[cfg(feature = "plugins")]
fn reported(a: &crate::engine::Analysis) -> Vec<Reported> {
    let mut out: Vec<Reported> = a
        .diagnostics
        .iter()
        .filter(|d| matches!(d.rule, "W001" | "W002" | "W003"))
        .map(|d| {
            let f = a.index.file(d.loc.file);
            let (line, column) = f.line_col(d.loc.start);
            Reported {
                path: f.rel_path.clone(),
                line,
                column,
                rule: d.rule,
                plugin_rule: crate::agents::plugins::origin(d).map(|(_, r)| r.to_string()),
                message: d.message.clone(),
            }
        })
        .collect();
    out.sort_by_key(Reported::line);
    out
}

/// What a fixture exercises, for `rosfix plugin test --coverage`. A plugin runs sealed in
/// the sandbox, so this is measured from outside: the rules it declares, the files it was
/// sent, and the launched nodes its findings point at.
#[derive(Debug, Default)]
pub struct Coverage {
    /// Rule ids the plugin declares (empty if it declares none).
    pub declared: Vec<String>,
    /// Fixture files rosfix indexed but did not send, because of the entry's `kinds`.
    pub not_sent: Vec<String>,
    /// Launched nodes no finding points into: `name (path:line)`.
    pub untouched_nodes: Vec<String>,
}

#[cfg(feature = "plugins")]
pub fn fixture_coverage(
    module: &Path,
    fixture: &Path,
    runtime: Option<&Path>,
) -> Result<Coverage, String> {
    let (a, config) = analyze_fixture(module, fixture, runtime)?;
    let spec = &config.plugins[0];
    let cx = crate::agents::Context {
        ix: &a.index,
        graph: &a.graph,
        config: &config,
    };
    let (_, stats) = crate::agents::plugins::run_with_stats(&cx, spec);
    let declared = stats
        .map(|s| s.rules.into_iter().map(|r| r.id).collect())
        .unwrap_or_default();
    let config_file = a.index.plugin_config_file(&config);
    let not_sent = a
        .index
        .sources
        .files
        .iter()
        .enumerate()
        .filter(|(id, _)| {
            !a.index.external_files.contains(id)
                && Some(*id) != config_file
                && !spec.kinds.is_empty()
                && !spec.kinds.contains(&a.index.kinds[*id])
        })
        .map(|(_, f)| f.rel_path.clone())
        .collect();
    let findings: Vec<_> = a.diagnostics.iter().filter(|d| d.rule == "W001").collect();
    let mut untouched_nodes = Vec::new();
    for n in a.graph.roots.iter().flat_map(|r| &r.nodes) {
        let span = n.decl.loc;
        let hit = findings.iter().any(|d| {
            d.loc.file == span.file && d.loc.start >= span.start && d.loc.start <= span.end
        });
        if !hit {
            let f = a.index.file(span.file);
            let label = n
                .fq_name
                .clone()
                .or_else(|| n.exec.clone())
                .unwrap_or_else(|| "?".into());
            let entry = format!("{label} ({}:{})", f.rel_path, f.line_col(span.start).0);
            if !untouched_nodes.contains(&entry) {
                untouched_nodes.push(entry);
            }
        }
    }
    Ok(Coverage {
        declared,
        not_sent,
        untouched_nodes,
    })
}

/// Analyses `fixture` with the plugin `module` as its one plugin (W003 on).
#[cfg(feature = "plugins")]
fn analyze_fixture(
    module: &Path,
    fixture: &Path,
    runtime: Option<&Path>,
) -> Result<(crate::engine::Analysis, crate::config::Config), String> {
    use crate::config::{Config, RawConfig};
    use crate::engine::{analyze, Options};

    if !module.is_file() {
        return Err(format!("{} is not a file", module.display()));
    }
    let abs = |p: &Path| std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()));
    let module = abs(module)?;
    if !fixture.is_dir() {
        return Err(format!("{} is not a directory", fixture.display()));
    }
    let mut table = match std::fs::read_to_string(fixture.join("rosfix.toml")) {
        Ok(text) => toml::from_str::<toml::Table>(&text)
            .map_err(|e| format!("{}: {e}", fixture.join("rosfix.toml").display()))?,
        Err(_) => toml::Table::new(),
    };
    let mut entry = toml::Table::new();
    entry.insert(
        "path".into(),
        toml::Value::String(module.display().to_string()),
    );
    if let Some(r) = runtime {
        entry.insert(
            "runtime".into(),
            toml::Value::String(abs(r)?.display().to_string()),
        );
    }
    match table.get_mut("plugins").and_then(toml::Value::as_array_mut) {
        Some(list) if list.len() == 1 => {
            if let Some(t) = list[0].as_table_mut() {
                t.extend(entry);
            }
        }
        Some(_) => {
            return Err("the fixture's rosfix.toml must list exactly one [[plugins]] entry".into())
        }
        None => {
            // Named after the file stem, as in a workspace's rosfix.toml.
            table.insert(
                "plugins".into(),
                toml::Value::Array(vec![toml::Value::Table(entry)]),
            );
        }
    }
    // The fix snapshot is not part of the workspace.
    if let Some(list) = table
        .entry("ignore")
        .or_insert_with(|| toml::Value::Array(Vec::new()))
        .as_array_mut()
    {
        list.push(toml::Value::String(format!("{FIXED_DIR}/**")));
    }
    let rules = table
        .entry("rules")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if let Some(r) = rules.as_table_mut() {
        r.entry("W003")
            .or_insert_with(|| toml::Value::String("on".into()));
    }
    let raw: RawConfig = toml::Value::Table(table)
        .try_into()
        .map_err(|e| format!("fixture rosfix.toml: {e}"))?;
    let config = Config::from_raw(raw, None)?;
    let a = analyze(fixture, &config, &Options::default());
    Ok((a, config))
}

/// A finding a fixture expects: a `expect: rule[, rule]` comment on its line.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Expected {
    pub path: String,
    pub line: usize,
    pub rule: String,
}

/// The `expect:` markers in the fixture's files (`# expect: r`, `// expect: r`,
/// `<!-- expect: r -->`; several rules separated by commas).
pub fn expectations(fixture: &Path) -> Vec<Expected> {
    let re = regex::Regex::new(
        r"(?:#|//|<!--)\s*expect:\s*([A-Za-z0-9_.\-]+(?:\s*,\s*[A-Za-z0-9_.\-]+)*)",
    )
    .expect("valid regex");
    let mut out = Vec::new();
    for entry in walkdir::WalkDir::new(fixture)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
    {
        let rel = entry
            .path()
            .strip_prefix(fixture)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        if rel == EXPECTED_FILE || rel == "rosfix.toml" || rel.starts_with("expected.fixed/") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            for cap in re.captures_iter(line) {
                for rule in cap[1].split(',') {
                    out.push(Expected {
                        path: rel.clone(),
                        line: i + 1,
                        rule: rule.trim().to_string(),
                    });
                }
            }
        }
    }
    out.sort();
    out
}

/// Problems with a run against the fixture's markers: expected findings that did not
/// appear, findings no marker expects, and plugin failures (W002).
pub fn check_expectations(expected: &[Expected], reported: &[Reported]) -> Vec<String> {
    let mut problems = Vec::new();
    let found: Vec<Expected> = reported
        .iter()
        .filter(|r| r.rule == "W001")
        .map(|r| Expected {
            path: r.path.clone(),
            line: r.line,
            rule: r.plugin_rule.clone().unwrap_or_default(),
        })
        .collect();
    for e in expected {
        if !found.contains(e) {
            problems.push(format!("missing:    {}:{} {}", e.path, e.line, e.rule));
        }
    }
    for (r, f) in reported.iter().filter(|r| r.rule == "W001").zip(&found) {
        if !expected.contains(f) {
            problems.push(format!("unexpected: {}", r.line()));
        }
    }
    for r in reported.iter().filter(|r| r.rule == "W002") {
        problems.push(format!("failed:     {}", r.line()));
    }
    problems
}

/// Lines only in `expected` (prefixed `-`) and only in `actual` (`+`).
pub fn difference(expected: &[String], actual: &[String]) -> Vec<String> {
    let missing = expected
        .iter()
        .filter(|l| !actual.contains(l))
        .map(|l| format!("- {l}"));
    let extra = actual
        .iter()
        .filter(|l| !expected.contains(l))
        .map(|l| format!("+ {l}"));
    missing.chain(extra).collect()
}

/// The newest modification time under `paths` (files, or directories walked without
/// `target/`, `.git/` and `__pycache__/`), for `--watch`.
pub fn newest_change(paths: &[&Path]) -> Option<std::time::SystemTime> {
    let skip = |e: &walkdir::DirEntry| {
        matches!(
            e.file_name().to_str(),
            Some("target" | ".git" | "__pycache__" | ".venv" | "node_modules" | "dist")
        )
    };
    paths
        .iter()
        .flat_map(|p| {
            walkdir::WalkDir::new(p)
                .into_iter()
                .filter_entry(move |e| !skip(e))
                .filter_map(Result::ok)
                .filter(|e| e.file_type().is_file())
                .filter_map(|e| e.metadata().ok()?.modified().ok())
        })
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unfilled(files: &[(String, String)]) -> Vec<&str> {
        const HOLES: [&str; 10] = [
            "__NAME__",
            "__RULE__",
            "__SUMMARY__",
            "__SUMMARY_LC__",
            "__SDK__",
            "__PIP__",
            "__USE__",
            "__BODY__",
            "__TEST__",
            "__IMPORT__",
        ];
        files
            .iter()
            .filter(|(_, t)| HOLES.iter().any(|h| t.contains(h)) || t.contains("__INCLUDE_TOML__"))
            .map(|(r, _)| r.as_str())
            .collect()
    }

    #[test]
    fn names_are_checked_and_every_template_is_filled() {
        let sdk = Sdk::Path("C:\\sdk".into());
        assert!(template("Bad", Lang::Rust, Template::Graph, &sdk).is_err());
        assert!(template("1x", Lang::Rust, Template::Graph, &sdk).is_err());
        for lang in [Lang::Rust, Lang::Python, Lang::Js] {
            for name in Template::NAMES {
                let t = Template::parse(name).unwrap();
                let files = template("my-rule", lang, t, &sdk).unwrap();
                assert!(
                    unfilled(&files).is_empty(),
                    "{name}: {:?}",
                    unfilled(&files)
                );
                let s = starter(t);
                // Every fixture marks at least one expected finding of the starter rule.
                let marked = files
                    .iter()
                    .filter(|(p, _)| p.starts_with("tests/fixture/"))
                    .any(|(_, text)| text.contains(&format!("expect: {}", s.rule)));
                assert!(marked, "{name}");
                assert_eq!(
                    files.iter().any(|(p, _)| p == "tests/fixture/rosfix.toml"),
                    s.include.is_some(),
                    "{name}"
                );
            }
        }
        let rust = template("my-rule", Lang::Rust, Template::Graph, &sdk).unwrap();
        let get = |p: &str| &rust.iter().find(|(r, _)| r == p).unwrap().1;
        assert!(get("Cargo.toml").contains("rosfix-plugin = { path = \"C:/sdk\" }"));
        assert!(get("README.md").contains("release/my-rule.wasm"));
        let py = template("my-rule", Lang::Python, Template::Params, &Sdk::Published).unwrap();
        assert!(py.iter().any(|(r, _)| r == "wit/deps/cli.wit"));
        assert!(py
            .iter()
            .any(|(r, t)| r == "README.md" && t.contains("include = [\"params\"]")));
    }

    #[test]
    fn create_refuses_a_non_empty_directory() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("p");
        let made = create(&p, "p", Lang::Rust, Template::Graph, &Sdk::Published).unwrap();
        assert!(made.contains(&"src/main.rs".to_string()));
        let err = create(&p, "p", Lang::Rust, Template::Graph, &Sdk::Published).unwrap_err();
        assert!(err.contains("not empty"), "{err}");
        assert_eq!(project_kind(&p).unwrap(), Project::Rust);
        assert!(project_kind(d.path()).is_err());
    }

    #[test]
    fn markers_are_read_and_compared_with_findings() {
        let d = tempfile::tempdir().unwrap();
        let w = |rel: &str, text: &str| {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        w("a/l.py", "x\ny  # expect: r1, r2\n");
        w("b/p.xml", "<!-- expect: r3 -->\n");
        w("c.cpp", "int x; // expect: r1\n");
        w(EXPECTED_FILE, "# expect: ignored\n");
        let e = expectations(d.path());
        let short: Vec<String> = e
            .iter()
            .map(|e| format!("{}:{} {}", e.path, e.line, e.rule))
            .collect();
        assert_eq!(
            short,
            ["a/l.py:2 r1", "a/l.py:2 r2", "b/p.xml:1 r3", "c.cpp:1 r1"]
        );

        let rep = |path: &str, line, rule: &'static str, pr: Option<&str>| Reported {
            path: path.into(),
            line,
            column: 1,
            rule,
            plugin_rule: pr.map(str::to_owned),
            message: "m".into(),
        };
        let reported = [
            rep("a/l.py", 2, "W001", Some("r1")),
            rep("a/l.py", 2, "W001", Some("r2")),
            rep("b/p.xml", 1, "W001", Some("r3")),
            rep("c.cpp", 4, "W001", Some("r1")),
            rep("rosfix.toml", 1, "W003", None),
        ];
        let problems = check_expectations(&e, &reported);
        assert_eq!(
            problems,
            ["missing:    c.cpp:1 r1", "unexpected: c.cpp:4:1 W001 m"]
        );
        let failed = [rep("rosfix.toml", 1, "W002", None)];
        assert!(check_expectations(&[], &failed)[0].starts_with("failed:"));
    }

    #[test]
    fn the_wasm_binary_is_found_in_cargo_messages() {
        let msgs = r#"{"reason":"compiler-artifact","target":{"kind":["lib"]},"filenames":["x/libserde.rlib"]}
{"reason":"compiler-artifact","target":{"kind":["bin"]},"filenames":["t/wasm32-wasip1/release/my-rule.wasm"]}
{"reason":"build-finished","success":true}"#;
        assert_eq!(
            wasm_artifact(msgs),
            Some(PathBuf::from("t/wasm32-wasip1/release/my-rule.wasm"))
        );
        assert_eq!(wasm_artifact("not json"), None);
    }

    #[test]
    fn difference_marks_missing_and_extra_lines() {
        let e = vec!["a".to_string(), "b".to_string()];
        let a = vec!["b".to_string(), "c".to_string()];
        assert_eq!(difference(&e, &a), ["- a", "+ c"]);
    }
}
