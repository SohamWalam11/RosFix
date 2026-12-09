# Rule plugins and custom rules

rosfix can check your team's own conventions, such as naming schemes, banned parameters or
required dependencies, without changing rosfix. There are three ways, from least to most
work:

| You want | Use | Code? |
|---|---|---|
| a pattern, a required or banned parameter, a naming scheme, a required dependency | [`[[custom_rules]]`](#custom-rules-in-rosfixtoml) in rosfix.toml | none |
| someone else's rule | [`rosfix plugin add`](#installing-plugins) | none |
| your own logic | a [plugin](#writing-a-plugin): a `.py` rule file, or Rust/Python compiled to WebAssembly | yes |

Plugins run in a sandbox ([hostbound](https://crates.io/crates/hostbound), on Wasmtime). A
plugin cannot read files, use the network, see environment variables or change anything.
It gets the workspace files as JSON on stdin and prints its findings as JSON on stdout.

## Custom rules in rosfix.toml

Each `[[custom_rules]]` entry is one rule: an `id`, an optional `message`, `help` and
`severity` (`info`, `warning` or `error`; default `warning`), and exactly one check. Its
findings are W004 `custom-rule`, with the message starting with the id. They work in every
rosfix build; no feature is needed.

```toml
[[custom_rules]]
id = "no-hardcoded-ip"
pattern = '\b(?:\d{1,3}\.){3}\d{1,3}\b'      # a regular expression
kinds = ["param_yaml", "launch_py"]          # optional: only these files (default: all)
allow = ['^127\.0\.0\.1$']                   # optional: matches that also match this are fine
message = "hard-coded address `{match}`"
help = "pass it as a parameter"
severity = "error"

[[custom_rules]]
id = "sim-time"
node_requires_param = "use_sim_time"         # every launched node sets it

[[custom_rules]]
id = "no-sim-time-in-prod"
node_forbids_param = "use_sim_time"          # no launched node sets it ...
value = true                                 # ... to true (omit: to anything)

[[custom_rules]]
id = "topic-snake-case"
topic_name = '^(/[a-z][a-z0-9_]*)+$'         # every topic a launched node uses matches

[[custom_rules]]
id = "node-snake-case"
node_name = '^[a-z][a-z0-9_]*$'              # every explicitly named node matches

[[custom_rules]]
id = "lint"
package_requires = "ament_lint_auto"         # every workspace package depends on it

[[custom_rules]]
id = "readme"
package_requires_file = "README.md"          # every workspace package has this file

[[custom_rules]]
id = "sim-arg"
launch_requires_arg = "use_sim_time"         # every launch file run as a root declares it

[[custom_rules]]
id = "scan-qos"
topic_qos = '^/scan'                         # endpoints on matching topics ...
reliability = "best_effort"                  # ... use this (reliable, best_effort)
# durability = "volatile"                    # and/or this (volatile, transient_local)

[[custom_rules]]
id = "rates"
param_range = '_rate$'                       # numeric parameters with matching names ...
min = 1                                      # ... are at least this
max = 1000                                   # ... and at most this (either may be left out)
```

| Check | Reports at | Placeholders in `message` |
|---|---|---|
| `pattern` | each match (once per place) | `{match}` |
| `node_requires_param` | the node in the launch file | `{node}`, `{param}` |
| `node_forbids_param` | the parameter value | `{node}`, `{param}`, `{value}` |
| `topic_name` | the endpoint in the node's source | `{topic}`, `{node}` |
| `node_name` | the node in the launch file | `{node}` |
| `package_requires` | the package's `package.xml` | `{package}`, `{param}` |
| `package_requires_file` | the package's `package.xml` | `{package}`, `{param}` |
| `launch_requires_arg` | the top of the launch file | `{param}` |
| `topic_qos` | the endpoint in the node's source | `{topic}`, `{node}`, `{value}` (the QoS found) |
| `param_range` | the value, in the launch file or parameter file | `{param}`, `{value}`, `{node}` |

**Where a rule applies.** Three optional keys narrow any rule:

```toml
paths = ["**/bringup/**"]     # only findings in files matching these globs
packages = ["nav", "arm"]     # only findings inside these packages
executables = ["driver"]      # only nodes started from these executables (node, topic,
                              # QoS and parameter checks)
```

**Fixes.** A `pattern` rule can replace what it matches. `$1` or `${name}` in `replace`
insert the regular expression's groups. The fix is shown as a suggestion; with
`autofix = true`, `rosfix fix --write` applies it after the usual verification (the
finding must disappear and no new error appear).

```toml
[[custom_rules]]
id = "loopback"
pattern = '\blocalhost\b'
kinds = ["param_yaml"]
replace = "127.0.0.1"
autofix = true
```

Without `message`, each check has a readable default. Graph checks use the resolved launch
graph, so namespaces and remaps are applied, and parameters set in parameter files count.
Values rosfix cannot know (a QoS profile it cannot evaluate, a parameter that is not a
literal, a launch file it could not fully read) are not reported. rosfix.toml is checked
when it is loaded: an invalid expression or glob, a missing or second check, or a key that
belongs to another check (such as `min` without `param_range`) is an error that names the
rule. `# rosfix:
ignore[W004]` hides one finding. When a rule needs logic that one check cannot express,
write a plugin.

## Installing plugins

Release binaries (GitHub releases, `pip install rosfix`, the Docker images) run plugins. A
`cargo install` build needs the `plugins` feature, which requires Rust 1.97 or newer:

```text
cargo install rosfix --features plugins
```

Find and add plugins with `rosfix plugin`:

```text
rosfix plugin search naming                      # the catalog, plugins/index.toml in this repository
rosfix plugin add topic-naming                   # a catalog name
rosfix plugin add ./build/my_rule.wasm           # a file (or a .py rule file)
rosfix plugin add https://example.com/rule.wasm  # an https URL
rosfix plugin add github:owner/repo@v1.2/rule.wasm   # a release asset; @latest for the newest
rosfix plugin list                               # what is configured, and does it run?
rosfix plugin update                             # fetch new versions and re-pin them
```

`add` copies the file into `tools/` (a file already inside the workspace stays where it
is), checks that it is WebAssembly, and appends a `[[plugins]]` entry to rosfix.toml pinned
to the file's SHA-256. For a download it also records `source`, the catalog name, URL or
`github:` source it came from. Comments and formatting in rosfix.toml are kept. A catalog
entry that publishes a hash is checked against it. Downloads happen only in `add` and
`update`; analysis never touches the network.

`rosfix plugin update [NAME...]` fetches each plugin again from its `source`. A changed
file replaces the one in `tools/` and its `sha256` is updated, so the change shows up in
review as a diff of rosfix.toml. Sources such as `github:owner/repo@latest/rule.wasm` pick
up new releases; a fixed tag only changes if the asset was replaced. `--check` only reports
what would change and exits with code 1 if anything would, which suits a scheduled CI job.
Plugins added from a local file have no `source` and are skipped.

**Provenance.** A hash proves the file did not change; it does not say who built it.
Release assets published with a GitHub build attestation
(`actions/attest-build-provenance`, as rosfix's own release workflow does) can also be
checked for that: `rosfix plugin add --verify` and `rosfix plugin update --verify` run
`gh attestation verify` on the download and refuse it unless it was built by a workflow in
the repository it came from. Catalog entries marked `attested = true` are always verified.
This needs the GitHub CLI, logged in.

`rosfix plugin list` runs every configured plugin on the workspace and shows, per plugin,
whether it ran, its findings, time and fuel used against its limit, and the rules it
declares. A broken plugin shows the W002 message with the fix, and `list` exits with code 1.
`rosfix plugin list --explain PLUGIN/RULE` shows one rule's summary, severity and link.

After you rebuild or update a plugin file, `rosfix plugin pin` (or `rosfix plugin pin
NAME`) records its new hash. To list your plugin in the catalog, add an entry to
[`plugins/index.toml`](../plugins/index.toml) in a pull request.

The entry `rosfix plugin add` writes, with every optional key:

```toml
[[plugins]]
path = "tools/no_hardcoded_ip.wasm"   # relative to the workspace root; a .wasm, or a .py rule file
kinds = ["launch_py", "param_yaml"]   # optional: files the plugin receives (default: all)
# name = "no_hardcoded_ip"            # optional: defaults to the file name without extension
# sha256 = "9f2c…"                    # optional: refuse to run the file if its hash differs
# fuel = 2000000000                   # optional limits; see "Limits" for the defaults
# timeout_ms = 10000
# memory_mb = 256
# options = { allow = ["10.0.0."] }   # optional: settings passed to the plugin as JSON (64 KiB max)
# include = ["params", "manifests"]   # optional: also send parsed parameter files / manifests
# rules = { hardcoded-ipv4 = "error" } # optional: per plugin rule: off, info, warning, error
# allow_fixes = true                  # optional: let `fix --write` apply this plugin's fixes
# cache = false                      # optional: run it every time, even on unchanged input
# runtime = "tools/rosfix-python-runtime.wasm"  # .py only: a runtime other than the installed one
```

A rosfix built without the feature refuses a `rosfix.toml` that lists plugins, rather than
silently skipping them.

In `rosfix lsp`, findings update when a plugin file (`.wasm`, `.py`) or rosfix.toml changes
on disk, for editors that support watched files (VS Code and most others). Plugin fixes
appear as quick fixes like rosfix's own. Hovering a plugin finding shows its plugin and
rule, and the link the plugin declared. In rosfix.toml, a code lens on each `[[plugins]]`
entry shows how many findings it reported in the last analysis, or why it failed.

## What you see

- **W001 `plugin-finding`**: one finding from a plugin. The message starts with
  `plugin/rule`, for example `no_hardcoded_ip/hardcoded-ipv4: …`. The severity comes from
  the plugin entry's `rules` table if it names the rule, else from the finding, else from
  the rule's declared default, else `warning`. `rules = { id = "off" }` turns one plugin
  rule off. Findings work like any other rule's: `# rosfix: ignore[W001]` hides one,
  `[rules] W001 = "off"` hides them all, and baselines apply.
- **W002 `plugin-failed`**: a plugin did not finish, so its checks are missing. The finding
  points at the plugin's `path` in rosfix.toml and names the cause:
  - the file is missing
  - a sandbox limit stopped it (fuel, timeout, memory); the help gives the line to add,
    such as `fuel = 8000000000`
  - it imports something it is not allowed
  - it crashed or exited with a non-zero code
  - it printed invalid output
  - the Python runtime is not installed (for a `.py` plugin)

  Up to five lines of the plugin's stderr are shown as help. W002 is an error, so a broken
  plugin fails CI instead of passing quietly.
- **W003 `plugin-log`** (info, off by default): one debug line a plugin wrote to its
  `log`. Turn it on with `[rules] W003 = "on"` while developing a plugin.
- **W004 `custom-rule`**: a finding from a `[[custom_rules]]` entry.

**Fixes.** A plugin may attach a fix to a finding. rosfix checks every edit: it must be in a
file the plugin was given, and edits must not overlap. Without `allow_fixes = true` the fix
is shown as a suggestion and never written. With it, `rosfix fix --write` applies the fix
only after the usual verification: re-analysis shows the finding gone and no new error.

In SARIF output (`--format sarif`), each plugin rule is a rule of its own, `plugin/rule`, so
code scanning groups its alerts and links the `url` the plugin declared. Results keep
`properties.plugin`, `properties.pluginRule` and `properties.rosfixRule = "W001"`. The rule's
`properties.sandbox` records what produced the findings: `path`, `module_sha256` (for a `.py`
plugin, of the Python runtime, plus `script_sha256`), `pinned`, `component`, the `fuel`,
`timeout_ms` and `memory_bytes` limits, and `cached` when the output was reused.

**Pinning.** With `sha256` set, rosfix hashes the plugin file (for a `.py` plugin, the rule
file) before every run and refuses to run it if the hash differs, reporting W002 with the
actual hash. `rosfix plugin pin` sets it.

## Writing a plugin

Start from a template. Each has a working rule, unit tests and a fixture workspace:

```text
rosfix plugin new my-rule                          # Rust
rosfix plugin new my-rule --lang python            # a Python rule file
rosfix plugin new my-rule --template text          # graph (default), text, params or manifest
```

| `--template` | Starter rule | Shows |
|---|---|---|
| `graph` | `node-unnamed`: launched nodes without a name | the launch graph |
| `text` | `todo-left`: `TODO` comments in launch and parameter files | file text and locations |
| `params` | `rate-positive`: `*_rate` parameters that are not positive | `include = ["params"]` |
| `manifest` | `lint-depend`: packages without a test dependency on `ament_lint_auto` | `include = ["manifests"]` |

Then, in the project:

```text
rosfix plugin test . tests/fixture           # build, then run it on the fixture in the sandbox
rosfix plugin test . tests/fixture --watch   # again on every change
rosfix plugin input tests/fixture            # the JSON the plugin receives there
rosfix plugin build                          # just build; prints the module path
```

**Fixtures.** `rosfix plugin test MODULE FIXTURE...` runs the plugin (a `.wasm`, a `.py`, or
a project directory, which is built first) on each fixture workspace, in the real sandbox.
Mark what it should report with a comment on the line, in any file of the fixture:

```python
Node(package="demo", executable="talker")  # expect: node-unnamed
```

`// expect: rule` and `<!-- expect: rule -->` work too, and `expect: a, b` expects two
rules. The test fails, listing each difference, when a marked finding is missing, when
an unmarked line has a finding, or when the plugin fails (W002). Alternatively, `--bless`
records the full output (`path:line:column RULE message`) in `FIXTURE/expected.txt`, and
later runs compare against it. A `rosfix.toml` in the fixture supplies `options`, `include`
and limits; its one `[[plugins]]` entry is pointed at the module under test. Several
fixtures can be given at once; the command exits with code 1 if any fails.

**Fix snapshots.** When a plugin attaches fixes, `--bless` also records the files those
fixes produce in `FIXTURE/expected.fixed/`, mirroring the fixture's layout (only changed
files are stored). Once that directory exists, every run applies the plugin's fixes in
memory and fails, naming the file and the first differing line, when the result differs
from the snapshot. Delete the directory to stop checking fixes; rosfix never analyses it.

`--coverage` adds what the fixtures leave untested. The plugin runs sealed in the sandbox,
so this is measured from the outside:

- declared rules with no `expect:` case in any fixture
- fixture files the plugin is never sent, because of the entry's `kinds`, so markers there
  can never pass
- launched nodes that no finding points at (fine when they are meant as negative cases)

**Python.** A Python plugin is a plain `rule.py`:

```python
from rosfix_plugin import Finding, RuleInfo

RULES = [RuleInfo("node-unnamed", "launched nodes need an explicit name")]

def rule(input):
    return [
        Finding.on(node.declared_at, "node-unnamed", "give the node an explicit name")
        for node in input.graph.nodes()
        if node.name is None
    ]
```

List the `.py` file as the plugin's `path`. rosfix runs it on its Python runtime: one
WebAssembly component (CPython and the [`rosfix-plugin` package](../sdk/python)) that each
rosfix release pins by hash. Install it once:

```text
rosfix plugin install-runtime
```

It also compiles the runtime into the compilation cache, so the first `.py` plugin run
loads compiled code instead of compiling CPython.

The rule runs in the same sandbox as any plugin. Python plugins get higher default limits
(see [Limits](#limits-and-what-they-protect)). The template's `tests/` run the rule with
plain `pytest`, without WebAssembly. To ship a standalone component instead of a `.py`
file, `rosfix plugin build` runs componentize-py with the template's `app.py` and `wit/`.

**JavaScript and TypeScript.** `rosfix plugin new my-rule --lang js` creates a project on
the [`rosfix-plugin` npm package](../sdk/js): `rule.js` holds the rule, `npm test` runs its
tests with `node --test`, and `rosfix plugin build` bundles it with esbuild and builds a
WASI 0.2 component with jco (componentize-js). `rosfix plugin test . tests/fixture` builds
it and runs it in the sandbox. The component embeds a JavaScript engine (about 12 MB); its
first run compiles it, and later runs load the compiled code from the cache.

**Rust.** A plugin is either a WASI preview 1 command module (`wasm32-wasip1`, what the
template builds) or a WASI 0.2 command component (`wasm32-wasip2`, or Python through
componentize-py; see [examples/plugins/python-unnamed-node](../examples/plugins/python-unnamed-node)).
rosfix detects which from the binary. The [`rosfix-plugin`](../crates/rosfix-plugin) crate
gives you typed input (files and launch graph) and handles the protocol. The Python package
has the same API.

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

What the SDK provides:

- **Typed input.** String fields are enums (`FileKind`, `NodeKind`, `EndpointKind`,
  `Implementation`, `Reliability`, `Durability`, `BuildType`, `DepKind`). Each has an
  `Unknown(String)` variant, so a plugin keeps working when rosfix sends a value it does
  not know yet.
- **Settings.** `input.options::<T>()` deserialises the entry's `options` into your type.
- **Locations.** `File::find(text)`, `File::tokens(pred)`, `File::at_byte(offset)`,
  `File::span(start, end)`, `File::lines()` and `File::line_text(n)` give 1-based lines and
  columns counted in characters, the way rosfix expects them. `Finding::on(&at, rule,
  message)` reports at any location, including `node.declared_at`, `param.at` and
  `endpoint.at`.
- **Graph queries.** `graph.nodes()`; per launch file `topics()` (publishers and
  subscriptions grouped by resolved name), `services()` and `actions()` (servers and
  clients), `topic(name)`, `node(fq_name)`, `endpoints()` and `is_complete()` (false when
  rosfix could not see every node's source).
- **Richer findings.** `.related(&at, message)` points at other relevant places;
  `.fix(Fix::new(description).replace(&start, &end, text))` proposes an edit.
- **Rule metadata.** `Plugin::new().rule(RuleInfo::new(id, summary).severity(..).url(..))`
  declares the plugin's rules; then rosfix rejects findings with any other rule id.
- **Debugging.** `debug!("...")` writes a line that rosfix shows as W003.
- **Robustness.** Duplicate findings (same place and rule, common when two launch files
  include the same file) are dropped. A panic prints one line with its cause to stderr,
  which W002 shows.
- **Host tests.** `rosfix_plugin::testing::InputBuilder` builds the input without JSON
  (including `option`, `params_file` and `manifest`), and `.check(rule)` runs the rule
  through the same parsing and protocol check as inside rosfix; `.output(&plugin, rule)`
  returns the whole output. `summary(&findings)` formats findings as
  `path:line:column rule`.

Three example plugins use the SDK, and rosfix's test suite builds each one to Wasm and
runs it end to end:

| Example | Shows |
|---|---|
| [`no-hardcoded-ip`](../examples/plugins/no-hardcoded-ip) | Scanning file text with `File::tokens`; `options`; a declared rule; `debug!` |
| [`require-use-sim-time`](../examples/plugins/require-use-sim-time) | Launch-graph parameters; `Node::param` |
| [`topic-naming`](../examples/plugins/topic-naming) | Endpoints from node source; `LaunchFile::topics`; related locations; a rename fix |

```text
rustup target add wasm32-wasip1
cd examples/plugins/no-hardcoded-ip
cargo build --release --target wasm32-wasip1
# -> target/wasm32-wasip1/release/rosfix-plugin-no-hardcoded-ip.wasm
```

Rules for a plugin:

- **Imports:** only WASI: `wasi_snapshot_preview1` functions for modules, or WASI 0.2
  interfaces for components. Any other import is refused before the plugin runs.
- **Environment:** there are no preopened directories, environment variables or network
  access. Components may import `wasi:sockets`, but every socket operation fails.
  `argv[0]` is the plugin name.
- **Input:** read all of stdin, then write one JSON document to stdout and exit with code 0.
- **Output size:** stdout is limited to 4 MiB and at most 1,000 findings are used.
- **Determinism:** fuel limits are deterministic, but clocks and random numbers come from
  the host. Do not use them if you want the same findings on every run; rosfix reuses
  a plugin's output for unchanged input unless its entry sets `cache = false`.

### Input (stdin), protocol 1

```json
{
  "protocol": 1,
  "plugin": "no_hardcoded_ip",
  "files": [
    { "path": "pkg/launch/robot.launch.py", "kind": "launch_py", "text": "from launch import …" }
  ]
}
```

- `path` is relative to the workspace root, with `/` separators.
- `files` holds every file rosfix indexed from the workspace (filtered by `kinds` when set).
  Installed ROS packages and rosfix.toml are not included.
- `kind` is one of:
  `manifest`, `cmakelists`, `setup_py`, `setup_cfg`, `launch_py`, `launch_xml`,
  `launch_yaml`, `param_yaml`, `rviz`, `urdf`, `cpp`, `python`, `security`, `bt_xml`, `moveit`,
  `gzbridge`, `ros1`, `interface`, `other`.
- A plugin should check `protocol` and exit with an error if it is not a version it knows.
- Unknown fields must be ignored: rosfix may add fields within protocol 1.

Optional fields, added within protocol 1:

| Field | Sent | Holds |
|---|---|---|
| `rosfix` | always | The rosfix version, such as `"0.2.6"`. |
| `options` | when the entry sets `options` | The `options` table as a JSON object. |
| `params` | with `include = ["params"]` | Parameter files: `{ path, sections: [{ node, at, params: [{ name, value, raw, at }] }] }`, keys flattened with dots. |
| `manifests` | with `include = ["manifests"]` | Package manifests: `{ path, name, dir, build_type, depends: [{ name, kind, at }] }`. `kind` is `depend`, `build`, `build_export`, `exec`, `test` or `buildtool`; `build_type` is `ament_cmake`, `ament_python`, `cmake` or `unknown`. |

Files named in `params` and `manifests` may be used in findings and fixes even when `kinds`
left their text out.

**Versioning.** `protocol` changes only for a change that would break existing plugins.
Everything new arrives as optional fields within the current version, as above, so a
plugin built today keeps working with later rosfix releases. The SDKs ignore unknown
fields and map unknown enum values to `Unknown`.

### The launch graph (`graph`)

`graph` is rosfix's resolved launch graph. Use it instead of re-parsing launch files when a
rule is about nodes, parameters or topics:

```json
"graph": { "launch_files": [ {
  "root": "pkg/launch/robot.launch.py",
  "partial": false,
  "nodes": [ {
    "kind": "node",
    "package": "pkg", "executable": "driver",
    "name": "drv", "namespace": "/robot", "fq_name": "/robot/drv",
    "declared_at": { "path": "pkg/launch/robot.launch.py", "line": 5, "column": 9 },
    "implementation": "resolved",
    "parameters": [ { "name": "rate", "value": 5, "raw": null, "at": { "…": "…" } } ],
    "remaps": [ { "from": "/robot/scan", "to": "/front/scan" } ],
    "endpoints": [ { "kind": "subscription", "name": "/front/scan",
                     "type": "sensor_msgs/msg/LaserScan",
                     "qos": { "reliability": "best_effort", "durability": null, "depth": 10, "keep_all": false },
                     "at": { "…": "…" } } ],
    "endpoints_complete": true
  } ]
} ] }
```

Notes on the fields:
- **Launch files:** there is one entry per launch file analysed as a root. A node started
  through an include appears under the root that included it.
- **`partial`:** `true` when some launch content could not be interpreted (for example
  dynamic Python), so the node list may be incomplete.
- **`kind`:** `node`, `lifecycle_node`, `composable` or `container`.
- **`implementation`:** `resolved` (the source is in the workspace), `external` (an
  installed package) or `unresolved`.
- **`parameters`:** listed in load order; the last entry for a name wins. `value` is JSON,
  or `null` when the value is not a literal, in which case `raw` holds it as written.
- **`remaps` and endpoint names:** fully resolved against the node's namespace.
- **`endpoints`:** come from the node's source code, after remapping. When
  `endpoints_complete` is `false`, some may be missing (unlinked source, unknown name).

### Output (stdout)

```json
{
  "findings": [
    {
      "path": "pkg/config/driver.yaml",
      "line": 3,
      "column": 11,
      "rule": "hardcoded-ipv4",
      "message": "IPv4 address `10.0.0.7` is hard-coded",
      "severity": "warning",
      "help": "pass it as a launch argument or parameter"
    }
  ]
}
```

| Field | Required | Rules |
|---|---|---|
| `path` | yes | One of the input files, or a file the `graph` points at (a launch file, node declaration, parameter value or endpoint source), even when `kinds` left its text out. |
| `line`, `column` | no | 1-based. `column` counts characters. Both default to 1. A column past the end of the line is clamped to the line end. |
| `rule` | yes | 1-64 characters of `A-Z a-z 0-9 _ - .`. |
| `message` | yes | Non-empty. Cut at 2,000 characters. |
| `severity` | no | `info`, `warning` or `error`. Defaults to the rule's declared severity, else `warning`. |
| `help` | no | Shown under the finding. |
| `related` | no | Up to 10 `{ path, line, column, message }`: other places that explain the finding, in files the plugin may report on. |
| `fix` | no | `{ description, edits: [{ path, line, column, end_line, end_column, text }] }`: 1-100 non-overlapping edits replacing the text from the start up to (not including) the end, each in a file the plugin was given, at most 64 KiB of text each. |

Besides `findings`, the output may hold:

| Field | Holds |
|---|---|
| `rules` | Up to 200 `{ id, summary, severity, url }` declarations. When present, findings with an undeclared `rule` are rejected; `severity` is the rule's default and `url` (http or https) is linked from its findings. |
| `log` | Debug lines, reported as W003 (at most 100 lines of 500 characters). |

Unknown fields are rejected. A finding that breaks these rules is dropped and counted in a
W002 finding; the rest are still reported.

## Limits and what they protect

The sandbox enforces these limits. The defaults can be raised per plugin within these caps.
Components (`.py` plugins on the Python runtime, and componentize-py builds) get higher
defaults, because starting CPython alone takes about 3 billion instructions.

| Limit | Default | Cap | Stops |
|---|---|---|---|
| `fuel` (WebAssembly instructions) | 2,000,000,000; components 20,000,000,000 | none | runaway computation, deterministically |
| `timeout_ms` | 10,000; components 60,000 | 600,000 | runaway computation and plugins stuck waiting in a WASI call |
| `memory_mb` | 256 | 4,096 | memory growth (one budget for the plugin's memory and tables) |
| stdout / stderr | 4 MiB / 64 KiB | fixed | output floods |
| imports | WASI only (preview 1, or 0.2 for components) | fixed | access to anything else |
| module size | 64 MiB | fixed | compile-time cost (a componentize-py plugin is about 19 MiB) |

The sandbox also keeps hostbound's tight WASI limits:
- 256 open handles
- 1 MiB per host call
- 64 KiB per random-number request

`rosfix plugin audit` runs the `wasm-hostile` suite (endless loops, memory, table and stack
bombs, denied imports, output floods, a module that sleeps forever, ...) in this build's
plugin sandbox and checks that each guest is stopped; `--plugin NAME` uses that entry's
limits. A 20 MiB module is reported as accepted: modules up to 64 MiB are allowed on purpose.

What the sandbox does not cover is described in hostbound's threat model. The parts that matter
for plugins:
- Compiling a very large or unusual module can take a long time; the compile cannot be
  interrupted. Only add plugins you got from a source you trust about as much as a build
  dependency.
- A plugin can still report misleading findings. rosfix validates where findings point, not
  whether they are true.

Compiled code is also kept in Wasmtime's on-disk compilation cache, in your user cache
directory (the same cache the `wasmtime` CLI uses), not in the workspace. A repository
therefore cannot plant compiled code. The first run of a large plugin pays the compile; later
runs load it. For a componentize-py plugin, measured in a release build on a busy CPU, that
was 18.5 s for the first run and 0.7–2 s afterwards.

Compiled plugins are cached for the life of the process, which keeps `rosfix lsp` fast. A
cached plugin is recompiled when its bytes or limits change.

Plugins run in parallel, up to four at a time (each may use up to its memory limit);
findings are reported in the same order however the runs finish.

**Result cache.** A plugin's output is reused when nothing it depends on changed: the
same module (for a `.py`, the same runtime), the same input JSON (which holds the script,
the files it is sent, the graph and `options`), the same limits and the same rosfix
version. Outputs are kept in memory and in `plugin-results/` under rosfix's cache
directory (`ROSFIX_CACHE_DIR`, else the platform cache directory), at most 512 entries;
only runs that exited normally are stored. A plugin that reads clocks or random numbers
can give different output on the same input: set `cache = false` on its entry to run it
every time. `rosfix plugin list` and `plugin profile` always run plugins.

When a limit stops a plugin, the W002 help names the limit and the line to raise it, at
four times the current value (twice for memory) within the caps. `rosfix plugin list`
shows how much fuel each plugin used, so you can see how close to its limit it runs.

`rosfix plugin profile [NAME…] [--runs 5]` runs plugins several times on the workspace and
shows where the time goes:

```
rate  (Python, 3 run(s); times are min / median / max)
  input    0 / 0 / 0 ms           2.1 KiB sent
  load     2059 ms first run, at most 5 ms after (compiled once per process)
  run      27 / 32 / 34 ms        34 ms of timeout 60000 ms (0.1%)
  output   0 / 0 / 0 ms           114 B, 0 finding(s)
  fuel     16055762 of limit 20000000000 (0.1%)
  memory   12.7 MiB of 256.0 MiB (5.0%)
```

- `input` is building and encoding what the plugin is sent.
- `load` is compiling it, or finding it in the compilation cache.
- `run` is time in the sandbox.
- `output` is checking what it printed.

When fuel, time or memory passes half its limit, a tip suggests a value with twice the
headroom, since a larger workspace may need it.

## Cookbook

Ten common team rules, the simplest way to write each. Custom rules go in rosfix.toml; the
plugin recipe is the `rule(input)` of a Python `rule.py` that starts with
`from rosfix_plugin import Finding` (Rust is the same with the Rust SDK).

**1. No hard-coded IP addresses** (custom rule):

```toml
[[custom_rules]]
id = "no-ip"
pattern = '\b(?:\d{1,3}\.){3}\d{1,3}\b'
kinds = ["param_yaml", "launch_py", "launch_xml"]
allow = ['^127\.0\.0\.1$', '^0\.0\.0\.0$']
message = "hard-coded address `{match}`"
```

For an allow list set per robot, use the `no-hardcoded-ip` plugin (`rosfix plugin add
no-hardcoded-ip`) with `options = { allow = ["10.0.0."] }`.

**2. Every node sets `use_sim_time`** (custom rule):

```toml
[[custom_rules]]
id = "sim-time"
node_requires_param = "use_sim_time"
```

**3. Nobody ships `use_sim_time: true`** (custom rule, for a production launch tree):

```toml
[[custom_rules]]
id = "no-sim-time"
node_forbids_param = "use_sim_time"
value = true
severity = "error"
```

**4. Topic names are snake_case** (custom rule; the `topic-naming` plugin adds a rename fix):

```toml
[[custom_rules]]
id = "topic-case"
topic_name = '^(/[a-z][a-z0-9_]*)+$'
message = "topic `{topic}` of `{node}` is not snake_case"
```

**5. Node names carry a team prefix** (custom rule):

```toml
[[custom_rules]]
id = "node-prefix"
node_name = '^nav_'
message = "node `{node}` must start with `nav_`"
```

**6. Every package runs the linters** (custom rule):

```toml
[[custom_rules]]
id = "lint"
package_requires = "ament_lint_auto"
```

**7. No `print()` in nodes** (custom rule):

```toml
[[custom_rules]]
id = "no-print"
pattern = '^\s*print\('
kinds = ["python"]
message = "use the node's logger instead of print()"
```

**8. Rates must be positive** (custom rule):

```toml
[[custom_rules]]
id = "rate-positive"
param_range = '_rate$'
min = 0.001
message = "`{param}` is {value}; rates must be positive"
```

**9. Every subscribed topic has a publisher in the same launch file** (plugin):

```python
def rule(input):
    out = []
    for lf in input.graph.launch_files:
        if not lf.is_complete():
            continue  # some nodes or endpoints are unknown: stay silent
        for topic in lf.topics():
            if topic.subscriptions and not topic.publishers:
                _node, sub = topic.subscriptions[0]  # (node, endpoint) pairs
                out.append(Finding.on(sub.at, "orphan-sub", f"nothing publishes `{topic.name}`"))
    return out
```

**10. Lidar subscriptions use sensor-data QoS** (custom rule):

```toml
[[custom_rules]]
id = "scan-qos"
topic_qos = '(^|/)scan$'
reliability = "best_effort"
message = "`{topic}` is {value}; use SensorDataQoS"
```

Check what each object holds with `rosfix plugin input` on your workspace, and the SDK's
reference in [sdk/python](../sdk/python) or [crates/rosfix-plugin](../crates/rosfix-plugin).
