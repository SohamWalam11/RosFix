# rosfix

<!-- mcp-name: io.github.SohamWalam11/rosfix -->

[![CI](https://github.com/SohamWalam11/RosFix/actions/workflows/ci.yml/badge.svg)](https://github.com/SohamWalam11/RosFix/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/rosfix.svg)](https://crates.io/crates/rosfix)
[![PyPI](https://img.shields.io/pypi/v/rosfix.svg)](https://pypi.org/project/rosfix/)
[![VS Code Marketplace](https://img.shields.io/visual-studio-marketplace/v/rosfix.rosfix?label=VS%20Code)](https://marketplace.visualstudio.com/items?itemName=rosfix.rosfix)
[![Open VSX](https://img.shields.io/open-vsx/v/rosfix/rosfix?label=Open%20VSX)](https://open-vsx.org/extension/rosfix/rosfix)
[![Hugging Face](https://img.shields.io/badge/%F0%9F%A4%97-rosfix--assist-yellow)](https://huggingface.co/SohamW11/rosfix-assist)
[![License: MIT/Apache-2.0](https://img.shields.io/badge/License-MIT%2FApache--2.0-blue.svg)](#license)

rosfix is a static checker for ROS 2 misconfigurations that fail silently.

ROS 2 configuration is spread over launch files, parameter YAML, C++/Python nodes,
`package.xml`/CMake/`setup.py`, URDF/xacro, controller, Nav2, MoveIt and ros_gz_bridge configs.
Many mistakes in those files are never reported at runtime. A parameter under the wrong node key
is dropped, a remap that matches nothing does nothing, and a RELIABLE subscriber never hears a
BEST_EFFORT publisher.

rosfix reads the whole workspace, resolves the launch graph the way ROS 2 would (namespaces,
remaps, launch arguments, includes, parameter-file matching), links every launched node to its
source code, and reports what will not work before you run anything.

- It runs on Linux, macOS and Windows without a ROS installation, and uses your installed ROS 2
  when a shell is sourced.
- It is single-threaded by default and typically uses 10–50 MB of RAM. It needs no GPU.
- When a fact cannot be resolved statically, the checks that depend on it are turned off
  instead of guessing.
- Every automatic fix is re-checked against the whole workspace before a file is written.

The website, [sohamwalam11.github.io/RosFix](https://sohamwalam11.github.io/RosFix/), runs
rosfix in the browser (your files stay in the tab), lists every rule, holds the manual, and
links every published version.

## Prerequisites

- One of: Python 3 with `pip` (PyPI), Rust 1.88 or newer (crates.io), Docker, or nothing at all
  for the prebuilt binaries.
- Optional: a sourced ROS 2 shell (Humble, Jazzy, Kilted or Rolling), so rosfix also reads the
  installed packages.
- Optional: Docker, for `--verify-build` and `rosfix confirm`.

## Install

| Channel | Command |
|---|---|
| PyPI (adds `ros2 rosfix`) | `pip install rosfix` |
| crates.io (Rust 1.95+) | `cargo install rosfix` |
| Docker | `docker run --rm -v "$PWD:/ws" ghcr.io/sohamwalam11/rosfix:jazzy-lite /ws` |
| Prebuilt binaries | [GitHub releases](https://github.com/SohamWalam11/RosFix/releases) (Linux x86_64/aarch64, macOS x86_64/arm64, Windows x86_64; about 15 MB) |

There are Docker images for `humble`, `jazzy` and `kilted` (`ghcr.io/sohamwalam11/rosfix:<distro>-lite`,
or `:v0.3.2-<distro>-lite` for a fixed version). Every channel ships the same binary, with the fix
ranker and knowledge packs built in. See the
[install guide](https://github.com/SohamWalam11/RosFix/blob/main/crates/ros2-safety-lint/docs/install.md).

## Quick start

```bash
cd ~/ros2_ws
rosfix                        # analyse the workspace in the current directory
rosfix --distro jazzy         # also check nodes from installed packages (Nav2, ros2_control, …)
rosfix fix                    # preview verified automatic fixes as a diff
rosfix fix --write            # apply them
```

Typical output:

```
warning[P003]: `deadzon` is not declared by node `/joy_node` … help: Did you mean `deadzone`?
```

Exit codes: `0` clean, `1` findings at or above `--fail-on` (default `warning`), `2` usage or tool
error.

## What it checks

139 rules in 23 agents: 20 domain agents, `plugins` and `custom` (rule plugins and team rules
in `rosfix.toml`), plus `core`, which reports files it could not parse:

| Agent | Rules | Example |
|---|---|---|
| `params` | P001–P010 | YAML key `controller_server` while the node runs as `/robot1/controller_server`; `max_velocty` (typo) not declared by the node; `max_vel: 1` for a `double` (crashes at startup); missing `ros__parameters`; value outside a declared range; parameter renamed between distributions; two parameters that contradict each other; `get_parameter` of a name never declared; `declare_parameter` inside a callback. |
| `topics` | T001–T006 | Subscriber on `/scan` while the publisher is on `/robot1/scan`; remap of a name the node never uses; one topic with two message types; a name rcl rejects at startup (`2d_scan`, `cmd-vel`). |
| `executor` | E001–E004 | Synchronous service call / future wait / spin inside a callback that shares the callback group (or a single-threaded executor) with the response, which deadlocks; sleep in a callback; subscription, timer or parameter callback whose returned handle is discarded, so its callback never runs; two launched nodes whose callbacks call each other's services synchronously, so both wait forever. |
| `control` | C001–C013 | Controller joint not in any `<ros2_control>` block; velocity controller on a position-only joint; controller type typo; `<ros2_control>` joint missing from the URDF; spawned controller never defined; `update_rate` the controller manager cannot run; spawner `-c` naming no manager; `robot_description` parameter the Jazzy manager ignores; old `mimic` parameter. |
| `packaging` | L001–L020 | Launch file starts an executable the package does not build/install; dependency used but not in `package.xml`; `setup.cfg` without `install_scripts`; `launch/` never installed; dependency `rosdep` cannot resolve; `install()` of a path that does not exist; Python subpackage missing from `setup.py`; `camera_info_url` without a scheme or with a missing file; no `ament_package()`, or an ament_python `setup.py` without the ament index marker, so ROS 2 tools cannot find the package; a test-only dependency required outside `if(BUILD_TESTING)`, or no build tool declared (both info). |
| `launch` | A001–A007 | `$(var x)` never declared; declared argument never used; two nodes with the same fully qualified name; xacro `robot_description` without `ParameterValue(..., value_type=str)`, parsed as YAML; `LoadComposableNodes` into a container that does not exist; `ExecuteProcess(cmd=['ros2 run a b'])`; `Command(['xacro', path])` without a space. |
| `simtime` | S001–S005 | Some nodes on simulated time, others on wall time; simulator launched but a node not using `/clock`; a sim-time node stamping messages with `rclcpp::Clock().now()` or `time.time()`, or storing `now()` (still 0) in its constructor. |
| `qos` | Q001–Q006 | RELIABLE subscription on a BEST_EFFORT publisher (incl. RViz displays); TRANSIENT_LOCAL subscription on a VOLATILE publisher; `qos_overrides` in YAML for an endpoint that does not accept overrides (silently ignored); KEEP_ALL or depth-0 QoS in a node with intra-process communication. |
| `nav2` | N001–N006, N008–N011 | Plugin listed without a section; plugin type typo; frame not in the URDF; degenerate footprint; inflation radius smaller than the robot; plugin renamed between distributions; unknown behavior-tree node; map YAML whose image is missing. |
| `lifecycle` | M001–M003 | Lifecycle node no manager activates; manager lists a node that does not exist; `on_activate` override that never activates the publishers. |
| `tf` | F001–F008 | Frame with two parents; bad `static_transform_publisher` arguments; leading slash in a lookup; cycle in the static tree; `odom` → `base_link` from both robot_localization and diff_drive_controller; TransformListener in a callback or a dying local; `lookupTransform(…, now())` without a timeout. |
| `network` | D001–D005 | Invalid `ROS_DOMAIN_ID`; unknown `RMW_IMPLEMENTATION`; missing DDS profile file; deprecated `ROS_LOCALHOST_ONLY`; invalid Zenoh setting. |
| `security` | X001–X006 | Unauthenticated participants allowed; `<default>ALLOW`; wildcard grants; expired permissions; unknown enclave; node publishing a topic its SROS2 policy denies. |
| `moveit` | V001–V006 | `kinematics.yaml` group not in the SRDF; integer joint limit; SRDF names a joint the URDF lacks; MoveIt controller no ros2_control config defines; Humble-style `planning_plugin` on Jazzy. |
| `urdf` | U001–U006 | Element urdfdom rejects; impossible inertia; missing `package://` mesh; empty joint-limit range; `<gazebo reference>` to no link; simulator plugin that does not exist on Jazzy. |
| `gzbridge` | G001–G005 | ROS/Gazebo type pair `ros_gz_bridge` cannot convert; malformed bridge argument or YAML entry; one-way bridge pointing the wrong way. |
| `ros1` | O001–O003 | ROS 1 launch file, `ros/ros.h` include or catkin package left in a ROS 2 workspace. |
| `interfaces` | I001–I002 | `.msg` field `myField` (ROS 2 needs `my_field`); bare `Header` instead of `std_msgs/Header`; `.srv` separator `--- ` with a trailing space. |
| `api` | K001–K006 | `shared_from_this()` in a constructor; rclpy service callback that never returns the response; action goal never finished, or cancel always rejected; rclpy publisher without QoS; zero-period timer. |
| `localization` | H001–H003 | robot_localization `*_config` list that is not 15 entries; AMCL/slam_toolbox on a default `base_footprint` the URDF lacks; slam_toolbox `map_start_pose` that is not `[x, y, theta]`. |
| `plugins` | W001–W003 | A finding from a rule plugin; a plugin that fails or hits a limit; a plugin's debug lines (off by default). |
| `custom` | W004 | A team rule written in `rosfix.toml`, such as a node that must set `use_sim_time`. |

`rosfix rules` lists all rules; `rosfix explain P001` explains one and lists research papers
on that class of problem, with DOIs.

rosfix tracks the facts it cannot resolve statically (dynamic launch code, parameters declared
by plugins, external packages), and the checks that depend on them stay silent.
`rosfix graph` shows what rosfix understood.

## Works with your installed ROS

In a sourced ROS 2 shell, rosfix reads the installed environment (`AMENT_PREFIX_PATH`): installed
packages, their executables, pluginlib plugins and rclcpp components, and the launch and parameter
files of packages your launch files include.

For nodes from installed packages (Nav2, ros2_controllers, MoveIt 2, rviz, ros_gz, camera and
lidar drivers, … from 58 upstream repositories) it uses a built-in knowledge pack per
distribution (Humble, Jazzy, Kilted; Rolling uses the newest), extracted from their source. For example,
`controller_frequency: 20` for Nav2's controller server is reported as a startup crash even
though Nav2's source is not on your machine.

- The distribution comes from `ROS_DISTRO`, `--distro`, or `distro = "jazzy"` in `rosfix.toml`.
  Without one, the packs are not used, because parameter names differ between distributions.
- `--ros-prefix` points at another install; `--no-ros` ignores the installed environment.

Each pack records every node's declared parameters (with type and default) and its topic
endpoints with the QoS its source requests. An endpoint that asks for the system-default profile
is kept as *unknown*, since the middleware decides it. Each distribution also embeds the keys
`rosdep` can resolve (4,590 Humble, 4,696 Jazzy, 3,990 Kilted). The packs are published as a
[dataset on Hugging Face](https://huggingface.co/datasets/SohamW11/rosfix-knowledge-packs).

## Usage

```bash
rosfix check ~/ros2_ws/src                     # analyse a directory
rosfix check --format sarif -o rosfix.sarif    # for GitHub code scanning
rosfix check --format json                     # stable, versioned JSON
rosfix check --format rdjson | reviewdog -f=rdjson -reporter=github-pr-review  # fixes as PR suggestions
rosfix check --format gitlab -o gl-code-quality-report.json   # GitLab Code Quality (rosfix init --gitlab)
rosfix check --since origin/main               # only findings that involve files this branch changed
rosfix graph --format mermaid                  # resolved launch graph (text, json, dot, mermaid)
rosfix graph --format callbacks                # static callback graph: executors, timers, subscriptions
rosfix sarif merge rosfix.sarif clang-tidy=ct.txt -o all.sarif   # one SARIF file with other checkers
rosfix schema -o schemas                       # JSON Schema per node, so editors check parameter YAML
rosfix drift --params dump.yaml                 # files vs a running system (ros2 param dump)
rosfix why amcl -p laser_max_range             # where a node's parameter comes from, and which value wins
rosfix why amcl --set laser_max_range=100      # what if: findings that appear or disappear with that value
rosfix bisect P003                             # the commit that introduced a finding (temporary worktree)
rosfix confirm --launch bringup.launch.py      # build and launch in Docker; confirm findings at runtime
rosfix diff sim.launch.py robot.launch.py      # nodes, parameters and remaps that differ between two setups
rosfix fix --patch-dir patches/                # one patch + commit message per package, for upstream PRs
rosfix fix --write --trusted                   # write only fixes of rules whose fixes you kept before
rosfix migrate --to kilted                     # what breaks on another ROS distribution
rosfix doctor                                  # version, packs, Docker/colcon/rosdep, and this shell's ROS 2 setup
rosfix doctor --online                         # ... and whether a newer rosfix is out
rosfix triage launch.log                       # explain errors in a failed launch log
rosfix init                                    # write rosfix.toml and a GitHub workflow
rosfix status                                  # what each agent checked, found, and what limits it
rosfix report -o report.html                   # one HTML page: findings, agents, launch graph
rosfix dashboard                               # open your findings over time, fixes and usage in the browser
rosfix dashboard --web                         # the same page on the project website; your data stays in the URL after #
rosfix shell src                               # interactive, with history and Tab completion
rosfix docs                                    # the full manual, built into the binary
```

The original flags (`rosfix --fix --write`, `--print-graph`, `--list-rules`, …) keep working.
The full command reference is in the
[manual](https://github.com/SohamWalam11/RosFix/tree/main/crates/ros2-safety-lint/docs)
and in `rosfix docs`.

### Editors

`rosfix lsp` is a language server: findings as you type, fixes as quick fixes, the rule's explanation and the symbol on hover,
go-to-definition and find-references for parameters and topics across the launch graph,
and launch argument values shown inline. The VS Code extension, on the
[VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=rosfix.rosfix) and on
[Open VSX](https://open-vsx.org/extension/rosfix/rosfix) for Cursor, VSCodium and Windsurf
(`code --install-extension rosfix.rosfix`), starts it for each workspace folder with a package.xml. It also runs the commands from the
palette: fix all with a diff preview, where a parameter comes from (`why`), explain a rule,
the launch graph, the report, migrate, triage, doctor and init. It adds a status bar count,
a `rosfix: check` task and a `$rosfix` problem matcher.

### AI assistants

`rosfix mcp` is a Model Context Protocol server (MCP 2024-11-05 to 2026-07-28). An assistant
can run the analysis, read rules, ask where a parameter's value comes from, look up a topic or
a node, check its own edit before making it (`verify_edit`), and preview verified fixes.
Fixes are written with `--allow-write`, or after you pick them in a form your client shows.
See `rosfix docs commands` for all 17 tools.

```bash
claude mcp add rosfix -- rosfix mcp /path/to/ws
```

### GitHub Actions

```yaml
- uses: actions/checkout@v4
- uses: SohamWalam11/RosFix@v0.3.2
  with:
    path: src
    distro: jazzy
    fail-on: error
    pr-suggestions: "true"   # verified fixes as one-click suggestions on pull requests
    plugins: "true"          # fetch `extends`, install the Python runtime, cache plugin results
    pr-dashboard: "true"     # one PR comment with the counts and a dashboard link for the run
```

The action downloads the checksum-verified release binary and uploads SARIF to code scanning.
Each rule links to its section of [docs/RULES.md](docs/RULES.md). Each plugin rule shows up as
its own code scanning rule, with the link the plugin gives. To install from crates.io instead,
copy the
[workflow template](https://github.com/SohamWalam11/RosFix/blob/main/.github/workflows/ros2-safety-lint-template.yml).

With `pr-dashboard`, the action keeps one comment per pull request, updated on every push,
with the finding counts and a link that opens the dashboard for that run. The data is in the
link after `#`, so the website never receives it (needs `pull-requests: write`).

### Configuration (`rosfix.toml`)

```toml
ignore = ["third_party/**"]
test_paths = ["**/test/**"]           # executor rules skip these
external_topics = ["/scan"]           # provided outside this workspace
fail_on = "error"
distro = "jazzy"                      # enables the knowledge pack without a sourced shell
online = false                        # allow --online lookups by default
# searxng_url = "https://searx.example.org"

[rules]
P003 = "off"
Q004 = "warning"
```

Unknown keys and rule IDs are errors. Suppress one finding with a comment on
the same or previous line: `# rosfix: ignore[P003]` (also `//` and `<!-- -->`). To adopt rosfix on
an existing codebase, run `--write-baseline rosfix-baseline.json` once and
`--baseline rosfix-baseline.json` afterwards: only new findings are reported.

To share one configuration across repositories, list the shared files in `extends`. They are
applied in order, before the workspace's own settings:

```toml
extends = [
  "../shared/rosfix.toml",                           # a path: a monorepo or git submodule
  "github:my-org/rosfix-config@v3/rosfix.toml",      # or a file in a repository (or https://)
]
```

Tables merge key by key, and the workspace's own value wins. `ignore`, `external_topics`,
`custom_rules` and `plugins` are combined. Remote files are downloaded only by
`rosfix config fetch`, so analysis stays offline. Run it again to pick up changes, or pin a
tag such as `@v3` to keep everyone on the same version. A remote file cannot list plugins. `rosfix config show` prints the configuration in effect.

### Your own rules

Simple team rules need no code. Write them in rosfix.toml; findings are W004:

```toml
[[custom_rules]]
id = "sim-time"
node_requires_param = "use_sim_time"     # also: pattern, node_forbids_param, topic_name,
                                         #       node_name, package_requires
```

Anything more needs a rule plugin: a WebAssembly module or a plain Python rule file.
Release binaries run them; a `cargo install` build needs `--features plugins` (Rust 1.97+).

```text
rosfix plugin search naming          # the plugin catalog
rosfix plugin add topic-naming       # download, pin by SHA-256, add to rosfix.toml
rosfix plugin list                   # does each plugin run? findings, time, fuel
rosfix plugin update                 # fetch new versions, re-pin them
rosfix plugin new my-rule --lang python --template params   # write your own
rosfix plugin test . tests/fixture --watch                  # check it against `# expect:` markers
```

Each plugin runs in a sandbox ([hostbound](https://crates.io/crates/hostbound)) with no file,
network or environment access, and with limits on fuel, time and memory. It reads the
workspace files as JSON on stdin and writes findings to stdout.
- Findings are reported as W001.
- A plugin that fails or hits a limit is reported as W002, at its entry in rosfix.toml,
  with the line that fixes it.
- Debug lines from a plugin are W003 (off by default).

Plugin fixes are shown as suggestions. They are written only when the plugin's entry sets
`allow_fixes = true`, and then only after the same verification rosfix's own fixes get.
Plugins are written with the `rosfix-plugin` SDK, in Rust
([crates/rosfix-plugin](crates/rosfix-plugin)), Python ([sdk/python](sdk/python)) or
JavaScript/TypeScript ([sdk/js](sdk/js)).

See [docs/PLUGINS.md](docs/PLUGINS.md) for custom rules, the plugin commands, the protocol
and a cookbook of ten common rules, and [examples/plugins](examples/plugins) for working
plugins.

## Fixes

### Automatic fixes

Only local, mechanical fixes are automatic, such as `1` to `1.0`, renaming a misspelled key,
adding a `<depend>` or installing `launch/`. Every candidate fix is applied in memory, the whole
workspace is re-analysed, and the fix is kept only if its finding disappears and no new error
appears. Files are then written atomically. Everything else is shown as a suggestion.

### Build check (`--verify-build`)

`--fix --verify-build` copies the workspace to a temporary directory and builds it before and
after the fixes, in a network-less `ros:<distro>` container when Docker is available, otherwise
with your local `colcon`. Fixes that break a build that worked are not written.

### Fix assistant (`--assist`)

Some findings have no mechanical fix, e.g. a parameter written as `max_lin_vel` when the node
declares `max_linear_velocity`. Each such finding carries the closed set of valid values rosfix
knows (declared parameters, `<ros2_control>` joints, URDF frames, executables, enclaves).
`--assist` picks one of them with a built-in learned ranker: 16 string features per option
(edit distances, n-gram overlap, abbreviation and word-prefix coverage, …) scored by a tiny neural
network. It has 289 weights and 32 normalisation constants (about 1.3 KB), compiled into the
binary, and needs no model files, ML runtime, GPU or network. It scores a finding in microseconds.

It is trained on 16,456 misspellings of names from the knowledge packs and 10,874
real-context cases: names in launch and parameter files of 135 of 1,052 public ROS 2 repositories,
misspelled the same way, with the options rosfix offers at that place. The mistakes are
generated, not collected from users. Evaluation uses held-out packages and names. A test case
is dropped if its name also occurs in training, because packages share many names. The ranker
also abstains when none of the options is the intended one, for example a remap of a name the
node never uses.

Over 5 package folds (9,547 held-out cases, synthetic and real) it picks the right value 6,438
times against 4,171 for plain lexical ranking, and makes 50 wrong picks against 54. On the shipped
model's own held-out cases it is right 1,471 times against 1,118, with 4 wrong picks instead of 14.
Fold 1 remains its weak spot, with more wrong picks than lexical ranking (1.8% vs 1.1%).

| held-out (shipped model, fold 0) | cases | lexical: correct / abstain / wrong | learned: correct / abstain / wrong |
|---|---:|---|---|
| right answer offered | 2,161 | 1,118 / 1,042 / 1 | 1,471 / 689 / 1 |
| right answer absent (any pick is wrong) | 679 | 0 / 666 / 13 | 0 / 676 / 3 |

The previous model (trained on synthetic cases only) fixed all 28 misspelled executable names of
the mutation benchmark below (lexical: 12); that benchmark has not been re-run with this one.

The assistant chooses only among real options and abstains unless one is a clear winner. It
writes no text of its own. Every choice is verified by re-analysis. Because verification cannot prove intent,
assisted fixes are written only with `--fix --write --accept-assist`.

Weights and model card: [SohamW11/rosfix-assist](https://huggingface.co/SohamW11/rosfix-assist).
Training and evaluation:
[training/README.md](https://github.com/SohamWalam11/RosFix/blob/main/training/README.md).

#### Larger assist models (in development)

`--model` selects the ranker: `builtin` (default), a downloadable tier, or a `.rfm` file path.
Tiers also see the rule and the source lines around the problem, not only the two names. They
are one int8 transformer in different sizes. They run on any CPU without a GPU, network or
Python, and give bit-identical results on every machine.

| tier | stored numbers | file | per candidate, 64-token input* |
|---|---:|---:|---:|
| builtin | 321 | in the binary | < 0.01 ms |
| nano | 1.46 M | 1.6 MB | 5 ms |
| mini | 5.32 M | 5.5 MB | 25 ms |
| base | 23.3 M | 23.6 MB | 85 ms |
| large | 311 M | 313 MB | 0.75 s |
| xl | 1.02 B | 1.03 GB | 1.9–2.1 s |

\* Median of 5 trials, one thread, on a 15 W laptop CPU (Intel Core 5 120U). Large and xl
are sized for training on a GPU and have not been trained; on the CPU they split their big
matrices and attention heads over up to 8 threads (`ROSFIX_MODEL_THREADS`), with the same
bits as on one thread. They were timed on a busy laptop, so their times vary.

No tier has been released yet. A tier name only loads a checksum-verified released file. Until
a tier beats the built-in ranker with no more wrong picks in every evaluation fold, rosfix uses
the built-in ranker.

`rosfix model list` shows each model's size, release status and installed file.
`rosfix model pull <tier>` downloads a released tier through the sandboxed network helper. It
accepts only the rosfix model repository and its download hosts, checking every redirect. It then
checks the size, SHA-256, format and tier against the release list built into rosfix before
installing the file. While nothing is released, `pull` says so and downloads nothing.

The first trained tier does not pass that bar. Over the 3,005 held-out cases of all five
folds, nano trained as a correction on top of the built-in ranker is correct 1,302 times against
1,298, with 48 wrong edits against 48; no fold passes the release gate. Weighting the
answer-absent cases four times (4 Dec) gave 1,305 against 1,298 with 50 wrong edits against 48
(fold 1 worse, the others equal), and mini as a correction on fold 0 was correct 637 times
against 738 with 6 wrong edits against 7, so neither is released. Trained alone it learns
the training names instead of comparing strings (fold 0: 9 correct and 25 wrong edits, against
738 and 7). Its training data: an 8,192-token byte-level BPE tokenizer learned from the config
files of 830 public ROS 2 repositories (2.71 bytes per token on 74 held-out repositories), and the
built-in ranker's 16,456 cases with rule and source context (65 tokens on average). Details,
per-fold results and logs:
[crates/rosfix-model](https://github.com/SohamWalam11/RosFix/tree/main/crates/rosfix-model).

A second nano run (8 December) weighs "answer absent" cases 4 times and keeps the built-in
ranker's pick whenever it makes one, so the tier only decides where the built-in ranker abstains.
Over the same 3,005 cases it is correct 1,305 times against 1,298, with 50 wrong edits against 48.
Four folds tie with the built-in ranker; fold 1 gains 7 correct picks but makes 2 more wrong ones,
so it still fails the gate. Its extra wrong picks are all cases where only a sibling name is
offered (`param1` for `param2`). A mini run on the 27,330 synthetic and real-context cases was
stopped in its first fold; base has not been trained.

## Online references (`--online`)

Off by default. With `--online` (or `online = true`), rosfix attaches links to related questions
on Robotics Stack Exchange and Stack Overflow, GitHub issues of the ROS organisations and ROS
Discourse threads (and your own SearXNG instance, if `searxng_url` is set). It also attaches up to
four research works on the finding's class of problem: papers from OpenAlex, Crossref and
OpenReview, arXiv preprints (Robotics, Software Engineering) and Zenodo replication packages,
each with its venue, year and DOI, with duplicates across sources removed. Security findings also
get the newest NVD vulnerabilities in ROS. Every rule has both kinds of query.

Queries are built only from the rule that fired: no file content, path, node or package name
leaves your machine (`--show-queries` prints them). The lookup runs in a separate helper process
restricted to an allowlist of HTTPS hosts, with no redirects, short timeouts and size limits.
Results are cached locally.

With `--online` and a known distribution, rosfix also covers launched packages outside the
embedded packs. It looks each one up in the public rosdistro index
of the distribution and downloads exactly the released source of that package (its tag in the
release repository, the source the binary packages are built from). If no release tag is known,
it downloads the repository at the distribution's branch. It runs its own extractors over that
source once and stores the result as a *local pack*
(`<cache>/rosfix/packs/<distro>/`, or `$ROSFIX_CACHE_DIR`). Later runs use the local packs without
network access.

For example, a typo in a `joy_node` parameter file is found only after `joy` has been fetched:

```
$ rosfix . --distro jazzy --online --show-queries
rosfix: online request: https://raw.githubusercontent.com/ros/rosdistro/master/jazzy/distribution.yaml
rosfix: online request: https://codeload.github.com/ros2-gbp/joystick_drivers-release/tar.gz/refs/tags/release/jazzy/joy/3.3.0-3
rosfix: online: built a local pack from joy 3.3.0-3 (released source) (1 package(s) with nodes)
rosfix: online: now covered: joy
warning[P003]: `deadzon` is not declared by node `/joy_node` … help: Did you mean `deadzone`?
```

Package names are matched against the downloaded index locally, so names of private packages
never leave the machine. The requests do show GitHub which public repositories you use. Archives
are unpacked with path checks and size limits. Only source, build and manifest files are kept,
nothing is executed, and the unpacked sources are deleted after the pack is built. A local pack
only adds packages; it never replaces what an embedded pack says. Delete the directory to drop
the local packs.

## Evaluation

### Speed and findings on five repositories

Measured on 24 November 2026 on shallow clones of each repository's default branch (release
build, one thread, median of three runs after one warm-up, peak working set).

| Repository | Files parsed | Wall time | Peak RAM | Findings |
|---|---:|---:|---:|---|
| ros2/demos | 145 | 0.15 s | 18 MB | E002 ×2, L002 ×8 |
| ros2/sros2 | 20 | 0.03 s | 11 MB | none |
| ROBOTIS-GIT/turtlebot3 | 63 | 0.07 s | 16 MB | E002 ×2, L002 ×8 |
| ros-controls/ros2_control | 124 | 0.60 s | 25 MB | none |
| ros-navigation/navigation2 | 778 | 2.08 s | 51 MB | L002 ×49, S002 ×9, A002 ×2, N009, P005, T003 |

The L002 findings are missing `package.xml` dependencies. For example, `turtlebot3_bringup`
starts `rclcpp_components`, `camera_ros` and `image_view` without declaring them. E002 findings
are sleeps inside executor callbacks. S002 flags nodes in Nav2 example launch files that run
beside a simulator without `use_sim_time`: low impact, but correct.

### Mutation benchmark

The benchmark injects realistic misconfigurations one at a time, in memory, at real
sites in 12 repositories (PX4-Autopilot, autoware, moveit2, navigation2, rmf_ros2, ros2_control,
rmw_fastrtps, demos, system_tests, turtlebot3, sros2, rmw_cyclonedds; at most 20 sites per
operator and repository). A mutation counts as detected only if the expected rule fires at the
mutated line.

| Mutation | Injected | Detected |
|---|---:|---:|
| `ros__parameters` misspelled (P002) | 50 | 50 |
| Nav2 plugin type typo (N002) | 40 | 40 |
| executable name typo in a launch file (L001) | 28 | 28 |
| parameter key typo (P003) | 20 | 20 |
| runtime dependency removed from package.xml (L002) | 16 | 16 |
| double written as integer (P004) | 4 | 4 |
| parameter key abbreviated (P003) | 3 | 3 |
| total | 161 | 161 |

These are synthetic, single-fault mutations designed alongside the tool, not a recall estimate for
bugs in the wild. The executor, QoS, ros2_control and topic agents are covered by unit tests but
had no mutation sites in this corpus.

### Hand review of the other findings

On the same 12 repositories, the 3 P003 findings in rmf_ros2 are real (undeclared `subns`,
`verbose` and `run_composition_command`). All 31 ROS 1 leftovers (O001, O002) are correct. The
20 moveit2 sources that include `ros/ros.h` or import `rospy` belong to no CMake target, so they
are dead code. The U002 finding is real too: MoveIt's PRBT test robot gives `prbt_flange`, a
revolute joint, zero inertia.

### Field study

rosfix was run on 826 rosdistro Jazzy repositories, twice at the same commits
(20 and 25 November 2026). Findings went from 3,307 to 4,295, mostly from rules added in
between. A hand check of about 40 new findings found them correct, and no triaged true positive
was lost
([comparison](https://github.com/SohamWalam11/RosFix/blob/main/research/data/s2_rerun_2026-11-25_fix.md)).

## Milestones

### 17 December 2026
- Release 0.3.2. **Knowledge packs from 58 upstream repositories (0.3.1: 9).** They cover the
  ROS 2 packages that the 1,960 GitHub repositories outside rosdistro launch or configure most
  often: rviz, rclcpp components, ros_gz, image_pipeline, MoveIt 2, rtabmap_ros, cartographer,
  topic_tools, joystick and teleop drivers, realsense, Orbbec, ZED, Ouster, SICK and RPLIDAR
  drivers, the Universal Robots, Franka and xArm drivers, mavros, foxglove_bridge,
  rosbridge_suite, apriltag_ros, TurtleBot3, mvsim, ros2_canopen and more. The Jazzy pack
  describes 136 packages (0.3.1: 44), 315 executables (96), 169 components (38), 12,999
  parameter declarations (3,051) and 973 plugins (281); Humble and Kilted grew alike.
- Upstream nodes whose topics or parameters come from helpers rosfix does not model
  (image_transport, message_filters, filter chains, parameter wrappers, and declarations in
  free functions through constants, as foxglove_bridge does) are marked open in the pack, so
  their remaps and parameters are not reported. Dependencies under
  `condition="$ROS_PYTHON_VERSION == 2"` count as ROS 1 dependencies, like `$ROS_VERSION == 1`.
- On the 826 cached Jazzy repositories, against 0.3.1: 4,424 findings before and after, and no
  hand-checked true positive lost. 15 new P003, all checked by hand: 9 real (ROS 1 parameter
  names on `joy_node`, `teleop_twist_keyboard`, apriltag_ros and mvsim, `world_frame` on the
  complementary filter, which reads `fixed_frame`, and `type` and `reliability` on topic_tools'
  relay) and 6 intentional or harmless. 16 false L009 for Python 2 dependencies are gone.
  [Review](https://github.com/SohamWalam11/RosFix/blob/main/research/data/s10_packs2_rerun.md).
- `rosfix dashboard` redesigned: a quality gate and "since the last scan" (new, came back,
  still open, fixed) on the overview, a finding sheet with the code, the fix as a diff and the
  rule's research, fixes grouped with their diffs, blind spots, and history that compares two
  runs. The page still runs offline from one file.
- ROS 2 ecosystem integrations, ready to submit (`integrations/`): an ament linter
  (`ament_rosfix`, xUnit for `colcon test-result`) and its CMake hook (`ament_cmake_rosfix`), the
  rosdep key `python3-rosfix-pip`, and a `ROSFIX` option for industrial_ci.
- [Release notes](https://github.com/SohamWalam11/RosFix/blob/main/docs/releases/v0.3.2.md).

### 16 December 2026
- Release 0.3.1. The VS Code extension is on the VS Code Marketplace and Open VSX
  (`rosfix.rosfix`). `rosfix dashboard` opens the dashboard as an app that runs offline from one
  page, and `rosfix dashboard --tui` shows it in the terminal. Opt-in telemetry
  (`rosfix telemetry on`, off by default and in CI) now also counts runs per ROS distribution,
  verified fixes written and reverted, and runs per hour. The maintainer console is no longer in
  rosfix. The plugin SDKs (`rosfix-plugin`) are published with each release, so projects from
  `rosfix plugin new` build from the public registries. rosfix is listed in the MCP Registry as
  `io.github.SohamWalam11/rosfix`.
- **55,457 real fix cases.** `rosfix-bench --tier-cases` corrupts real parameter and executable
  names at their real sites and keeps the cases rosfix reports. Besides the 10,874 rosdistro
  cases it found 44,583 in 473 of the 1,960 GitHub repositories. On the 38,383 held-out GitHub
  cases, which the built-in ranker never saw, the built-in ranker is correct 22,676 times with
  19 wrong edits (lexical ranking: 17,810 and 74). Rankers retrained on real cases alone, or on
  real and generated cases together, did not beat it: at most 19 wrong edits, the best real-only
  ranker is correct 18,572 times. 0.3.1 keeps the 8 December ranker.
- **Benchmark report for the assist tiers.** `rosfix-tier report` computes the release metrics
  from the held-out scores of every trained fold (name-disjoint cross-validation, int8 models as
  they would ship). Tiers decide only where the built-in ranker abstains. Top-1, top-3 and MRR
  rank the options of cases whose answer is offered. Precision and selective risk are over
  applied edits; false repair rate and abstention are over all cases. ECE uses 10 bins.

  | Metric | Built-in (321 numbers), 5 folds | Nano, 5 folds | Built-in, fold 0 | Nano, fold 0 | Mini, fold 0 |
  |---|---:|---:|---:|---:|---:|
  | Held-out cases | 3,005 | 3,005 | 1,791 | 1,791 | 1,791 |
  | Top-1 accuracy | 95.1% | 94.8% | 95.6% | 96.5% | 96.1% |
  | Top-3 accuracy | 98.7% | 98.8% | 99.3% | 99.6% | 99.6% |
  | MRR | 0.971 | 0.970 | 0.976 | 0.981 | 0.978 |
  | Correct / abstained / wrong | 1,298 / 1,659 / 48 | 1,305 / 1,650 / 50 | 738 / 1,046 / 7 | 738 / 1,046 / 7 | 738 / 1,046 / 7 |
  | Precision | 96.4% | 96.3% | 99.1% | 99.1% | 99.1% |
  | Recall | 72.0% | 72.4% | 69.5% | 69.5% | 69.5% |
  | False repair rate | 1.60% | 1.66% | 0.39% | 0.39% | 0.39% |
  | Selective risk | 3.57% | 3.69% | 0.94% | 0.94% | 0.94% |
  | Abstention rate | 55.2% | 54.9% | 58.4% | 58.4% | 58.4% |
  | Abstained when no option is right | 97.3% | 97.2% | 99.3% | 99.3% | 99.3% |
  | ECE | 0.079 | 0.107 | 0.089 | 0.124 | 0.126 |
  | Release gate | baseline | fails (fold 1 worse; no fold better) | baseline | equal, not better | equal, not better |

  Nano and mini rank better than the built-in ranker on fold 0 but change none of its
  decisions there, and their confidence is less well calibrated (higher ECE). No tier is
  released.

  Cost per candidate with the context full (the worst case), one laptop, `rosfix-model-bench`;
  peak RAM is loading and scoring alone (`--dir`):

  | Tier | Numbers | File | Load | CPU p50 / p95 | Tokens | Peak RAM |
  |---|---:|---:|---:|---:|---:|---:|
  | nano | 1.46 M | 1.6 MB | 16 ms | 22 / 41 ms | 128 | 9 MB |
  | mini | 5.32 M | 5.5 MB | 47 ms | 137 / 220 ms | 256 | 20 MB |
  | base | 23.3 M | 23.6 MB | 129 ms | 0.73 / 1.41 s | 384 | 72 MB |
  | large | 311 M | 313 MB | 1.7 s | 8.5 / 9.3 s | 512 | 900 MB |
  | xl | 1.02 B | 1.03 GB | 7.8 s | 16.6 / 18.6 s | 512 | 2,945 MB |

  Training on the CPU (no GPU): nano took 2,982–6,020 s per fold (5.7–9.0 cases/s; fold 4 ran
  alongside other jobs and took 67,944 s), mini 14,459 s for fold 0 (1.2 cases/s). Base, large
  and xl are not trained, so they have cost numbers only.

  Not measured yet: cross-file and cross-distro accuracy (each case has one source file and no
  distro label), INT8 degradation (only the int8 export of each trained fold was kept), and GPU
  training time.
- [Release notes](https://github.com/SohamWalam11/RosFix/blob/main/docs/releases/v0.3.1.md).

### 14 December 2026
- Release 0.3.0: 136 rules in 23 agents. It adds `rosfix mcp` (17 tools, five prompts, MCP
  2024-11-05 to 2026-07-28, `verify_edit` to check an assistant's edit before it is made), hover,
  go-to-definition, find-references and inline launch argument values in `rosfix lsp`,
  `rosfix drift --params`, `rosfix schema`, `rosfix sarif merge`, GitLab Code Quality output and
  a Dev Container Feature. Every 0.2.10 rule, flag and output format is kept.
- Rust 2024 edition and current dependencies (tree-sitter 0.27, toml 1.2, rustyline 19, …).
  Building from source now needs Rust 1.95. On 830 cached Jazzy repositories the upgrade changed
  no finding.
- [Release notes](https://github.com/SohamWalam11/RosFix/blob/main/docs/releases/v0.3.0.md).

### 12 December 2026
- **1,960 ROS 2 repositories outside rosdistro, listed on Hugging Face.** A GitHub topic search
  (`ros2`, `ros2-humble`, `ros2-jazzy`, `nav2`, `moveit2`, `micro-ros`, `autoware`) found 2,230
  repositories; 1,960 are not in rosdistro, up from 600. The list is
  `research/corpus/corpus_github.json` in
  [SohamW11/rosfix-knowledge-packs](https://huggingface.co/datasets/SohamW11/rosfix-knowledge-packs).
  These repositories have not been analysed or mined for repair cases yet.

### 10 December 2026
- **Two larger assist tiers for GPU training**, not trained yet:
  - `large`: 311 M numbers (24 layers × 1024 wide, 16 heads, context 512), a 313 MB file.
  - `xl`: 1.02 B numbers (20 layers × 2048 wide, 16 heads, context 512), a 1.03 GB file.
  - Where the numbers go: the feed-forward blocks hold about 65% and attention about 33%;
    the vocabulary is under 3%, against 72% in nano.
- **Threads for the big tiers**: large and xl split each matrix of 2 M weights or more by
  rows, and attention by heads, over up to 8 threads. Every value is computed as on one
  thread, so the scores are bit-identical. Nano, mini and base stay on one thread. Measured
  back to back on the same busy laptop, one thread against threads:

  | Tier, input | One thread | Threads |
  |---|---:|---:|
  | large, 64 tokens | 1.10 s | 0.75 s |
  | large, 512 tokens | 14.6 s | 6.1 s |
  | xl, 64 tokens | 4.2–5.2 s | 1.9–2.1 s |

### 9 December 2026
- `rosfix dashboard --period 7d|30d|90d|all` limits the history to a period, and
  `--export json|csv` writes your recorded runs without scanning. Each run now records its
  analysis time, and the page shows the average, fastest and slowest.
- Repair-case dataset on Hugging Face: the cases behind the fix assistant are in
  [rosfix-knowledge-packs](https://huggingface.co/datasets/SohamW11/rosfix-knowledge-packs)
  under `research/`, tagged `v0.2.9` (load with `revision="v0.2.9"`):
  - 16,456 synthetic cases.
  - Real-context cases: 8,149 under permissive licences (`real_cases.jsonl`) and 2,174 under
    copyleft licences (`real_cases_copyleft.jsonl`). Each row records its licence and source
    repository. 551 of the 10,874 come from code with no licence or a custom one and are not
    published.
  - The merged training set with the permissive cases (24,605), the built-in ranker's scores,
    the BPE tokenizer merges, and the repository lists of the corpus.
- **Nano with an abstain option**: nano as a correction on top of the built-in ranker, trained
  on 29,424 weighted synthetic and real-context cases. It is correct more often than the
  built-in ranker in folds 0–2, but makes more wrong edits in folds 0 and 2, so it fails the
  release gate:

  | Fold | Correct (nano / built-in) | Wrong edits (nano / built-in) |
  |---|---|---|
  | 0 | 1,415 / 1,332 | 116 / 115 |
  | 1 | 513 / 512 | 23 / 24 |
  | 2 | 416 / 359 | 38 / 17 |

**8 December 2026** (in development, not yet released)
- **Analysis speed**: recovering endpoint names from parameters made 0.3 slower than 0.2.10.
  Its regular expressions are now compiled once, and each file's parameter bindings are built
  once. Median of three runs, before and after the fix, with 0.2.10 for comparison:

  | Repository | Before | After | 0.2.10 |
  |---|---|---|---|
  | navigation2 | 13.7 s | 9.8 s | 10.7 s |
  | SMACC2 | 2.2 s | 1.4 s | 1.6 s |
  | aerostack2 | 3.2 s | 2.5 s | 2.4 s |
  | Self-Driving-and-ROS-2-Learn-by-Doing-Plan-Navigation | 5.2 s | 3.1 s | 2.2 s |

  The findings are identical before and after the fix. The last repository is still 0.9 s
  slower than with 0.2.10.
- **Pretrained nano**: nano's encoder was pretrained by masked-token prediction on ROS 2
  sources, then trained as a correction on top of the built-in ranker on 27,330 merged cases.
  On fold 0 it was correct 1,856 times against 1,838 for the built-in ranker, but made 13 wrong
  edits against 11, so it fails the release gate and is not released.

**2 December 2026**
- **135 rules**: `L018`–`L020` add three more catkin_lint-style checks next to `L014`–`L017`:
  a CMake `project()` name that differs from package.xml, a build type without its build file,
  and a `<build_depend>` CMake never finds (info). On the 830 field-study repositories they
  first reported 24 findings; 3 came from a superbuild with two `project()` calls and a package
  built from `pyproject.toml` alone, now accepted. The remaining 21 are L020 in 19 repositories
  (navigation2, rclcpp, demos among them), each a declared dependency that is stale or reached
  through another package. Earlier versions also skipped ROS 1 metapackages, wrapper macros
  that find dependencies, and `ament_export_dependencies`.
- **`rosfix why --set PARAM=VALUE`**: a what-if that changes the effective value in memory and
  lists the findings that would appear or disappear. Setting a `double` parameter to `5`
  reports the startup type error (P004) before anything runs.
- **`rosfix bisect RULE`**: the commit that introduced a finding, found by binary search in a
  temporary worktree (at most 4 analyses for 5 candidate commits in the test).
- **`rosfix fix --write --trusted`**: fixes are remembered as rule IDs with a hash; a rule whose
  fixes were written at least 3 times and never came back is trusted, and `--trusted` writes
  only those.
- **`rosfix confirm`**: builds and launches the workspace in a `ros:<distro>` Docker container
  with no network, then marks each finding confirmed or not reproduced from the running nodes
  and their parameter dumps. Checked against recorded output; not yet run against Docker.
- **GitHub Action `pr-dashboard`**: one pull-request comment with the counts and a dashboard
  link for the run. A weekly workflow publishes the ecosystem counts for the website.

**1 December 2026**
- **`rosfix dashboard`**: one page with the current scan, findings over time, fixes written
  and commands used, opened in the browser. Every command appends one line (about 230 bytes)
  to `history.jsonl` in the cache directory: the time and command, and for scans the
  workspace path, counts per severity and per rule, and fixes written. No file contents or
  finding messages are recorded, and nothing is sent anywhere; `ROSFIX_NO_HISTORY=1` turns it
  off. The page makes no network requests.
- **`--web`** opens the same page on the project website. The workspace path is cut to its
  folder name, and the data travels compressed in the URL fragment, which browsers never send
  to the server. Measured on five of the benchmark repositories:

  | Repository | Findings | Local page | `--web` URL |
  |---|---:|---:|---:|
  | autoware | 0 | 46 KB | 1,422 chars |
  | demos | 9 | 49 KB | 2,110 chars |
  | turtlebot3 | 11 | 49 KB | 2,291 chars |
  | moveit2 | 60 | 67 KB | 4,398 chars |
  | navigation2 | 65 | 70 KB | 4,158 chars |

  The page without data is 42 KB. It lists up to 300 findings and 100 runs per workspace, and
  `--web` falls back to the local file above 1.5 million fragment characters.

### 8 December 2026
- Rule plugins (W001–W003) and team rules in `rosfix.toml` (W004) count as two agents.
- Releases 0.2.7 and 0.2.8 are out on crates.io, PyPI, GitHub and as Docker images.
- Assist tier nano, retrained with "answer absent" cases weighted 4 times and deferring to the
  built-in ranker: 1,305 correct and 50 wrong edits over 3,005 held-out cases, against 1,298 and
  48. Fold 1 fails the release gate, so no tier is released.
- Fix ranker fine-tuned against wrong picks: training now weighs "answer absent" cases 4 times
  (`--absent-weight 4`), so a wrong pick costs more than a missed one. With plain calibration it
  passes the release gate over 9,547 held-out cases: 6,438 correct picks against 4,171 for lexical
  ranking (5,429 for the 4 December model), with 50 wrong picks against 54 (52). Same size,
  1.3 KB. Also tried and not shipped: a 3-seed ensemble, a calibration shift per rule, and a
  32-unit hidden layer (best 6,694 correct but 53 wrong, with 6 times the weights).

### 4 December 2026
- Fix ranker retrained with real context: 10,874 names from 135 of 1,052 public ROS 2 repositories
  join the 16,456 synthetic cases. Calibrated with a safety margin (`--calib-ratio 0.6`), it passes
  the release gate over 9,547 held-out cases: 5,429 correct picks against 4,172 for lexical
  ranking, with 52 wrong picks against 54. Without the margin it was right more often (6,923) but
  made more wrong picks (74), and was not shipped.

### 2 December 2026
- Package registration and build declarations (L014–L017, catkin_lint-style
  checks for ROS 2): an ament_cmake package without `ament_package()` or an ament_python
  `setup.py` without the ament index marker, so `ros2 run` and `ros2 launch` cannot find the
  installed package; a test-only dependency required outside `if(BUILD_TESTING)` and a
  package with no build tool declared (both info). On the 830 field-study repositories they
  report 19 findings, all reviewed by hand and all real. The review first removed 182 false
  positives, among them a CMake reader bug: an escaped quote in an unquoted argument
  (`-DROOT_DIR=\"${X}/\"`) made it lose the rest of the file, which also hid executables and
  install rules from the other packaging checks.
  [Review](https://github.com/SohamWalam11/RosFix/blob/main/research/data/s9_build_rules/REVIEW.md).

### 1 December 2026
- Website with an in-browser playground (`site/`, Leptos, published to GitHub Pages by
  `.github/workflows/site.yml`). The playground runs the real rosfix CLI, built for
  `wasm32-wasip1`, in a Web Worker over an in-memory file system: no server, and the files never
  leave the browser. On the parameter-typo example it reports the same P003, L002 and L003 findings
  as the native build, in 522 ms in headless Edge, and applies the verified fixes with one click.
  The checker download is 8.6 MB (2.5 MB gzip); the site itself is 0.8 MB of WebAssembly.
  C++ sources are not analysed in the browser build (tree-sitter's C code needs a WASI C
  toolchain); checks that need C++ facts stay silent there, as they do for any unresolved fact.
- The site also lists every published version (crates.io, PyPI, GitHub releases with SHA-256
  digests, Docker tags, rule counts and changes, generated by `scripts/site_releases.py`), all
  rules and the manual (exported from the registries by `site/catalog`, so they cannot drift),
  and the measured results listed here.
- New cargo features: `cli`, `shell` (the line editor) and `cpp`, all on by default.
  `--no-default-features --features cli` builds rosfix for WASI.
- Taxonomy coverage: Every sub-category of the ISSTA 2024 misconfiguration taxonomy
  (Canelas et al.), as Study 1's labelling guide lists it, is mapped to the rules that detect
  it: of 52 sub-categories, 22 are
  covered, 14 partly, 1 is a gap, and 15 cannot be detected from files (calibration, timing,
  the physical world). 266 of Study 1's 278 hand-labelled real fixes fall in covered
  sub-categories; measured recall on those fixes is a separate number (see Study 1).
  [Table](https://github.com/SohamWalam11/RosFix/blob/main/research/data/s7_coverage.md).
- ROSDiscover's benchmark, ported to ROS 2: Its 30 subjects are ROS 1 systems; the 14
  with both recovered architectures were rewritten as ROS 2 workspaces. With T005 on (the
  whole system is in the workspace, ROSDiscover's assumption) rosfix detects 5, ROSDiscover
  6; with default rules rosfix detects none. Each miss is explained in the
  [results](https://github.com/SohamWalam11/RosFix/blob/main/research/data/s8_rosdiscover/RESULTS.md).
  ROBUST's 221 bugs are all ROS 1, so its recall is not measured.

### 30 November 2026
- 128 rules in 21 agents: 28 new rules in two new agents (`api` for rclcpp/rclpy misuse,
  `localization` for robot_localization and slam_toolbox) and nine existing ones. Each one is
  backed by source code of the library it checks (rcl name validation, rclcpp_lifecycle, rclpy
  actions, robot_localization, controller_manager, MoveIt planning pipelines, slam_toolbox).
  On 830 cached Jazzy repositories they report 54 findings, all reviewed by hand. The first
  run reported 282; review removed 228 false positives. These were wrappers named like rclcpp's
  calls, one-shot timers, project-specific declaration helpers, xacro alternatives for another
  simulator, ROS 1 description collections and test fixtures.
  - Real problems found: rclpy publishers without QoS (vision_opencv,
    py_trees_ros), service callbacks that never return the response (grbl_ros), action
    servers that reject every cancel (jig, PyBulletFleet) or never finish a goal (flexbe),
    lifecycle nodes whose publishers are never activated (9 in 4 repositories), Jazzy
    controller managers given an ignored `robot_description` parameter (17) or an ignored
    `mimic` parameter (6), lookups at `now()` without a timeout (mola, SMACC2), and a
    constructor that stores `now()` under sim time (webots_ros2).
  - Fixing them exposed an extractor bug: `std::bind(&Cls<T>::cb, this)` was resolved to the
    class name, so a templated node's constructor counted as a callback. Callback names now
    drop template arguments first.

### 25 November 2026
- Released v0.2.3 on [crates.io](https://crates.io/crates/rosfix),
  [PyPI](https://pypi.org/project/rosfix/) (wheels for Linux x86_64/aarch64, macOS x86_64/arm64
  and Windows), GitHub Container Registry (Humble, Jazzy, Kilted images) and as prebuilt
  binaries, all from one tagged workflow with build provenance attestations.
- Assist tiers, runtime and trainer: an int8 transformer that scores the same closed
  candidate set as the built-in ranker, with the rule and the surrounding source as extra input,
  and gives bit-identical scores on every machine. `--model` selects it; only checksum-verified
  released files load. The first trained tier (nano) does not beat the built-in ranker, so none
  is released.
- Training is bit-identical across operating systems. Weight initialisation used the
  platform's `ln`/`cos`, so one seed trained different models on Linux, Windows and macOS (CI
  caught int8 export changing 34 of 300 decisions on Linux). It now uses exact operations only;
  300/300 decisions survive int8 export on all three.
- CI is green on Linux, Windows and macOS, with `cargo fmt` and `clippy -D warnings` enforced and
  the minimum Rust version raised to 1.88 (what the dependencies require).
- Field study re-run on 826 rosdistro Jazzy repositories at the same commits as on 20
  November. Findings went from 3,307 to 4,295, mostly from rules added since (L009 292, O002 96,
  N008 82, O001 55, U002 53) and 373 more L002 for launch files that import `launch_ros` without
  declaring it. A hand check of about 40 new findings found them correct, except U004 firing on
  URDF test fixtures that are broken on purpose. The re-run exposed one regression, now fixed:
  `if=`/`unless=` were not evaluated, so a confirmed S001 in rmf_demos was lost. rosfix now
  evaluates conditions with the arguments the launch graph passes, and no confirmed true positive
  is lost.
- 99 rules in 19 agents: six new rules for problems reported again and again on ROS
  Answers and in issue trackers. Measured on 830 cached Jazzy repositories:
  - E003: an rclcpp subscription, timer, service or parameter callback whose returned
    handle is dropped, so the callback never runs and nothing is logged. 22 first hits; 20
    were wrappers with the same name, deliberate wake-up timers, other libraries' functions or
    locals that live long enough, and are now excluded. The 2 left are real. sick_scan_xd
    (built with dynamic reconfigure) drops its LD-MRS parameter callback handle at the end of
    a function, so parameter updates never reach the driver. laser_filters creates a `scan`
    subscription that is destroyed at once (harmless: its callback is empty).
  - A004: `robot_description` from `Command([... xacro ...])` without
    `ParameterValue(..., value_type=str)`. launch parses it as YAML and fails once the URDF
    gains a `: `. 65 findings in 20 repositories, none of which wraps the value anywhere. A
    verified auto-fix wraps the command and adds the import.
  - S004 (wall-clock stamps in a sim-time node), Q006 (KEEP_ALL or depth-0 QoS with
    intra-process communication, TRANSIENT_LOCAL up to Humble) and I001/I002 (`.msg`,
    `.srv` and `.action` names and structure rosidl rejects): 0 findings on the corpus,
    which is expected for published code that builds and starts. First runs flagged ROS 1
    message sets in dual ROS 1/2 packages (fkie, foxglove); rosfix now checks only the files
    `rosidl_generate_interfaces` builds.
  - Dependencies declared only for ROS 1 (`condition="$ROS_VERSION == 1"`) no longer count as
    dependencies: on 51 dual repositories this removed 182 L009 and 4 O003 false positives. It
    also exposed an L002 for a `find_package` in the ROS 1 branch of a CMake file, which is
    now excluded.

### 24 November 2026
- 93 rules in 18 agents, including the new A003 (duplicate node name), F005 (tf cycle), L011
  (`install()` of a missing path) and L012 (Python subpackage not installed).
- Knowledge packs rebuilt from the Humble, Jazzy and Kilted branches. Two defects fixed:
  system-default QoS endpoints are now *unknown* (4, 6 and 8 endpoints were treated as the ROS
  default), and Nav2 AMCL's `add_parameter` declarations are now extracted (0/7/8 parameters
  became 45/53/54). Before, every AMCL parameter was reported as undeclared when Nav2 was
  installed from binaries.
- False positives for undeclared parameters (P003) dropped from 46 to 3 on the 12 benchmark
  repositories. Parameter libraries generated in CMake subdirectories and in workspace
  dependencies (MoveIt's smoothing filters) now count as declarations. The 3 that remain are real.
- Fix ranker retrained and evaluated on held-out cases that come from unseen packages
  and unseen names, over 5 folds. Shipped model: 69.5% correct vs. 54.1% lexical, 7 wrong picks
  vs. 30.
- Mutation benchmark 161/161 on 12 repositories at current revisions, and a hand review of
  every finding of the new rules on them (all accurate).
- Published on Hugging Face: the fix ranker and the knowledge packs.

## Resources

| | |
|---|---|
| Fix ranker (model card, weights) | [huggingface.co/SohamW11/rosfix-assist](https://huggingface.co/SohamW11/rosfix-assist) |
| Knowledge packs and repair cases (dataset) | [huggingface.co/datasets/SohamW11/rosfix-knowledge-packs](https://huggingface.co/datasets/SohamW11/rosfix-knowledge-packs) |
| Manual | [docs](https://github.com/SohamWalam11/RosFix/tree/main/crates/ros2-safety-lint/docs), or `rosfix docs` |
| Rust API | [docs.rs/rosfix](https://docs.rs/rosfix) |
| Contributing (architecture, adding a rule) | [CONTRIBUTING.md](https://github.com/SohamWalam11/RosFix/blob/main/CONTRIBUTING.md) |
| Issues | [github.com/SohamWalam11/RosFix/issues](https://github.com/SohamWalam11/RosFix/issues) |

The repository holds the `rosfix` library and CLI (`crates/ros2-safety-lint`), the benchmark,
training and pack-building tools (`crates/ros2-safety-mutate`), and the runtime and trainer for
the assist tiers (`crates/rosfix-model`).

## Citation

To cite rosfix in research:

```bibtex
@misc{walam2026rosfix,
  title  = {Cross-Language Static Analysis for {ROS} 2: Detecting Shadow Configuration Drift},
  author = {Walam, Soham Kishor},
  year   = {2026},
  note   = {rosfix, \url{https://github.com/SohamWalam11/RosFix}}
}
```

## Run tests

```sh
cargo test --workspace
```

Linting as in CI:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Author

👤 **Soham Kishor Walam**

* Github: [@SohamWalam11](https://github.com/SohamWalam11)
* Hugging Face: [@SohamW11](https://huggingface.co/SohamW11)

## 🤝 Contributing

Contributions, issues and feature requests are welcome!<br />Feel free to check the
[issues page](https://github.com/SohamWalam11/ros2-safety-lint/issues). Architecture and how to
add a rule are in [CONTRIBUTING.md](https://github.com/SohamWalam11/ros2-safety-lint/blob/main/CONTRIBUTING.md).

## Show your support

Give a ⭐️ if this project helped you!

## 📝 License

Copyright © 2026 [Soham Kishor Walam](https://github.com/SohamWalam11).<br />
Licensed under either of
[Apache License, Version 2.0](https://github.com/SohamWalam11/RosFix/blob/main/LICENSE-APACHE)
or [MIT License](https://github.com/SohamWalam11/RosFix/blob/main/LICENSE-MIT) at your
option.

***
_This README was generated with ❤️ by [readme-md-generator](https://github.com/kefranabg/readme-md-generator)_
