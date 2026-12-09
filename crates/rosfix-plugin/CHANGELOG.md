# Changelog

All notable changes to `rosfix-plugin`. The crate follows semantic versioning; the
plugin protocol has its own version (`PROTOCOL`), raised only for changes that break
existing plugins.

## 0.1.0 (unreleased)

First release, for protocol 1.

### Input

- `Input` with workspace `files` and the resolved launch `graph`: launch files, nodes,
  parameters, remaps, and endpoints with QoS.
- String-valued fields as enums with an `Unknown(String)` variant (`FileKind`,
  `NodeKind`, `Implementation`, `EndpointKind`, `Reliability`, `Durability`,
  `BuildType`, `DepKind`), so newer rosfix values do not break a plugin.
- `Input::options::<T>()`: the plugin's `options` table from rosfix.toml.
- `Input::rosfix`: the rosfix version that sent the input.
- `params` and `manifests`: parsed parameter files and package manifests, sent when the
  plugin's entry sets `include = ["params", "manifests"]`.

### Queries

- `Graph::nodes`, `LaunchFile::{node, endpoints, topics, topic, services, actions,
  is_complete}`, `Node::param`, `Manifest::depends_on`.
- `File::{lines, line_text, find, tokens, at_byte, span}`; columns count characters.

### Output

- `Finding` with severity, help, related locations (`Finding::related`) and fixes
  (`Finding::fix`, `Fix::{replace, insert}`).
- `Plugin::rule(RuleInfo)` declares rules: default severity, documentation URL, and
  rejection of undeclared rule ids by rosfix.
- `debug!` / `log()`: debug lines, shown by rosfix as W003 (off by default).
- Duplicate findings (same path, position and rule) are dropped.
- `run` / `Plugin::run`: stdin to stdout, protocol check, exit code 2 on error, and a
  one-line message on stderr when the rule panics.

### Testing

- `testing::InputBuilder` (with `option`, `params_file`, `manifest`), `NodeSpec`,
  `EndpointSpec`, `summary`, and `InputBuilder::output` for the whole output.
