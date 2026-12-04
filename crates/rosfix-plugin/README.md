# rosfix-plugin

Write [rosfix](https://crates.io/crates/rosfix) rules as WebAssembly plugins. rosfix gives a
plugin the workspace files and the resolved ROS 2 launch graph: nodes, fully qualified names,
bound parameters, remaps, and endpoints with QoS. The plugin returns findings.

```rust
use rosfix_plugin::{run, Finding, Input};

fn main() -> std::process::ExitCode {
    run(|input: &Input| {
        input
            .graph
            .nodes()
            .filter(|n| n.name.is_none())
            .map(|n| Finding::on(&n.declared_at, "node-unnamed", "give every node an explicit name"))
            .collect()
    })
}
```

- Typed input: string fields are enums with an `Unknown` variant for forward compatibility.
- Settings from rosfix.toml: `input.options::<MyOptions>()`.
- Locations in characters: `File::find`, `File::tokens`, `File::at_byte`, `File::span`,
  `File::lines`, `File::line_text`, `Finding::on`.
- Graph queries: `graph.nodes()`, `launch_file.topics()`, `.services()`, `.actions()`,
  `.topic(name)`, `.node(fq_name)`; parsed parameter files and manifests on request.
- Findings with related locations (`.related`) and fixes (`.fix`); rule metadata with
  `Plugin::new().rule(RuleInfo::new(..))`; debug lines with `debug!`.
- Duplicate findings are dropped; a panic prints its cause for rosfix to show.
- Host tests without Wasm:

```rust
use rosfix_plugin::testing::{summary, InputBuilder, NodeSpec};

// `rule` is the function you pass to `run`.
let findings = InputBuilder::new()
    .node(NodeSpec::new("cam", "driver"))
    .check(rule);
assert_eq!(summary(&findings), ["pkg/launch/test.launch.py:1:1 node-unnamed"]);
```

`rosfix plugin new my-rule` creates a project with a working rule, tests and a fixture
workspace (`--template graph|text|params|manifest` picks the starter rule). Check it in the
real sandbox; `plugin test` builds the project first and compares the findings with the
`# expect: RULE` markers in the fixture:

```text
rosfix plugin test . tests/fixture           # add --watch to re-run on every change
```

Then add the built plugin to a workspace; this copies it to `tools/` and pins its hash in
rosfix.toml:

```text
rosfix plugin add target/wasm32-wasip1/release/my-rule.wasm -C path/to/workspace
```

The protocol version changes only for breaking changes; new data arrives as optional
fields, so a plugin keeps working with later rosfix releases.

Release builds of rosfix run plugins; a `cargo install` build needs `--features plugins`.
Plugins run in a sandbox with no file, network or environment access. See rosfix's
[docs/PLUGINS.md](https://github.com/SohamWalam11/ros2-safety-lint/blob/main/docs/PLUGINS.md).

License: MIT OR Apache-2.0.
