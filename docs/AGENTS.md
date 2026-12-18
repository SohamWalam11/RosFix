# rosfix agents

rosfix has **23 agents** (139 rules): 20, one per problem area, plus `core`, which reports files
it could not parse, `custom`, which checks the `[[custom_rules]]` written in rosfix.toml, and
`plugins`, which runs WebAssembly rule plugins configured in rosfix.toml (both in
[PLUGINS.md](PLUGINS.md)). `rosfix rules` lists the rules. Not every agent is described in detail below. This page explains how they are triggered, what each one reads and reports, and how
they are tested.

## How agents are triggered

Agents are dispatched **on demand**: an agent runs only when the workspace contains something
it checks, and, when the workspace is re-analysed after an edit, only when a file it reads
changed. There is no message bus, no async tasks, and agents never call each other. One
analysis works like this:

```
files on disk ──► 1. index ──► 2. resolve ──► 3. agents ──► 4. post-process ──► report / fix
                  (facts)      (launch graph)  (sequential)   (config, suppressions)
```

1. **Index** (`workspace::index`): every relevant file is parsed once into *facts*:
   packages, executables, C++/Python nodes with their parameters, publishers,
   subscriptions, QoS and callbacks, parameter YAML sections, URDF links, joints and
   `<ros2_control>`, SROS2 policies, and parse errors.
2. **Resolve** (`resolve::build`): launch files are evaluated the way ROS 2 would (namespaces,
   remaps, launch arguments, includes, parameter files) into a **launch graph**. Each launched node is linked to the source class that implements it.
3. **Agents** (`agents::run`), dispatched per agent:
   - **inputs:** `inputs()` declares the file kinds the agent's findings depend on, directly
     or through the launch graph (e.g. `control` reads URDF, parameter YAML and manifests;
     `topics` reads everything the graph is built from).
   - **change event:** on a re-analysis, the engine compares file fingerprints with the previous
     run. An agent whose inputs did not change is **not run**: its previous findings are
     reused (`reuse` in `--stats`).
   - **trigger:** otherwise `relevant(cx)`, a cheap check of the facts, decides whether the
     agent has work at all. If not, it is skipped (`skip` in `--stats`).
   - **run:** `run(cx, out)` reads the shared, **read-only** index and graph and appends
     diagnostics.
   - `--agents a,b` restricts dispatch to those agents; `core` always runs.
4. **Post-process:** apply rule settings from `rosfix.toml`, `# rosfix: ignore[...]`
   comments and baselines.

The index and graph work like a read-only blackboard that every agent reads. Because agents
share no mutable state, the order is irrelevant to the results, each agent can be run alone,
and skipping an agent cannot change another agent's findings.

**The fix loop** (`--fix`) and the mutation benchmark re-analyse after in-memory edits. These
re-analyses are change events: a parse cache (`ExtractCache`) re-parses only edited files
(URDF/xacro is never cached because it includes other files), and only agents that read the
edited kinds of files run again. Fixes are kept only if their finding disappears and no new
error appears.

### Cost (Navigation2: 732 files, 50 launch graphs, 1161 nodes; release build, Windows laptop, warm)

| | before | after |
|---|---:|---:|
| full analysis | 2.6–3.8 s | 1.7–2.4 s |
| `--fix` (analysis + verification) | 4.3–5.3 s | 2.3–2.8 s |
| one re-analysis after an edit | ~2.5 s, 732 files parsed | **0.38 s**, 0.8 files parsed, 6.2 of 9 agents run |

The agents themselves take about 25 ms. The costs were parsing, which the cache removes on
re-analysis, and linking nodes to their source. That linking took 0.83 s; it is now memoized
per executable, so it takes 0.17 s. Findings are identical to before on Navigation2 and
ros2/demos. Output is now also deterministic: before, which site of a repeated finding was
reported depended on hash-map order and changed between runs. **The assistant** (`--assist`) runs after the agents, only on findings that
carry a set of valid replacement values (see [`training/README.md`](../training/README.md)).

The design rule for all agents: **when rosfix cannot know, it stays silent.** Facts that could
not be resolved statically (dynamic launch code, plugin-declared parameters, external
packages) are marked as unknown and turn the dependent checks off instead of guessing.

## The agents

Order is the execution order. "Trigger" is the agent's `relevant()` condition.

### 1. `core`: parse errors
- **Trigger:** at least one file failed to parse.
- **Reports:** `R001` (info): file could not be parsed, with the parser's first error line.
- **Why:** nothing fails silently. A broken YAML would otherwise hide every check on it.

### 2. `params`: parameters (`src/agents/params.rs`)
- **Trigger:** any parameter YAML file exists, or any launched node gets parameters.
- **Reads:** parameter files, the parameters each node instance receives in the launch graph,
  and the parameters its source code declares (`declare_parameter`, Python `declare_parameter`,
  knowledge packs for installed nodes).
- **Reports:**
  - `P001`: YAML key matches no launched node (e.g. `driver:` while the node is `/robot1/driver`), so the values are dropped.
  - `P002`: `ros__parameters` missing or misspelled.
  - `P003`: parameter not declared by the node, so it is ignored. Carries the declared names as options for `--assist`.
  - `P004`: wrong type (e.g. integer for a `double`), which throws at startup. Auto-fix `1` → `1.0`.
  - `P005`: a required parameter (declared without a default) is not provided.
- **Silent when:** the node's source is not found or declares parameters dynamically.

### 3. `topics`: topic wiring (`src/agents/topics.rs`)
- **Trigger:** at least one launched node is linked to its source (its endpoints are known).
- **Reads:** fully-resolved topic names of every publisher and subscription per launch graph
  (after namespaces and remaps).
- **Reports:**
  - `T001`: near miss: a subscriber has no publisher, but one exists on the same name in another namespace.
  - `T002`: remap of a name the node never uses, so it has no effect.
  - `T003`: one topic used with two message types.
  - `T004` (info): absolute name inside a namespaced node.
  - `T005` (off by default): subscription without any publisher.

### 4. `executor`: callbacks and deadlocks (`src/agents/executor.rs`)
- **Trigger:** some node's code contains a blocking call (sync service call, future wait,
  spin, sleep) or a dropped rclcpp handle.
- **Reads:** callbacks (subscriptions, timers, services; lambdas or member functions, one level
  of calls deep), their callback groups, and the executor the package uses.
- **Reports:**
  - `E001`: a blocking wait or sync call inside a callback whose response arrives through the same callback group or a single-threaded executor, or the node spun from inside its own callback. Either deadlocks. (Spinning a dedicated executor that owns a separate callback group is allowed.)
  - `E002`: a sleep inside a callback, which stalls every other callback on that executor thread.
  - `E003`: the shared pointer returned by `create_subscription`, `create_wall_timer`, `create_timer`, `create_service` or a parameter-callback registration is discarded, or kept only in a local of a function that returns. rclcpp holds only weak references, so the callback never runs.
- **Silent for:** test paths (`test_paths` in `rosfix.toml`), work handed to other threads,
  clients in a dedicated group with a multi-threaded executor. E003 is also silent for a local
  in a function that keeps running (it loops, sleeps, waits, spins or calls `run()`/`join()`),
  `main`, timers with an empty callback (created only to wake the executor), calls qualified with
  a namespace other than `rclcpp`, and names the workspace defines itself (wrappers such as
  `Led::create_subscription`).

### 5. `control`: ros2_control (`src/agents/control.rs`)
- **Trigger:** a URDF has a `<ros2_control>` block, or a YAML has a `controller_manager` section.
- **Reads:** URDF joints, `<ros2_control>` joints with command/state interfaces and hardware
  plugins, controller types and their `joints:`.
- **Reports:**
  - `C001`: a controller joint is not in any `<ros2_control>` block.
  - `C002`: the controller needs an interface the joint lacks (e.g. a velocity controller on a position-only joint).
  - `C003`: unknown controller type (typo).
  - `C004`: controller configuration mismatch.
  - `C005`: a `<ros2_control>` joint is missing from the URDF.
  - `C006`: hardware plugin missing.

### 6. `packaging`: build and install (`src/agents/packaging.rs`)
- **Trigger:** the workspace contains at least one package (`package.xml`).
- **Reads:** `package.xml`, `CMakeLists.txt` targets and installs, `setup.py`/`setup.cfg`,
  executables and files referenced by launch files.
- **Reports:**
  - `L001`: a launch file starts an executable that the package does not build or install.
  - `L002`: a dependency is used (launch file, `find_package`, import) but not declared in `package.xml`. Auto-fix adds the `<depend>`.
  - `L003`: Python package without `install_scripts` in `setup.cfg`.
  - `L004`: `launch/` or `config/` used at runtime but never installed.
  - `L005`: a referenced parameter or launch file does not exist.
  - `L018`–`L020` (catkin_lint's manifest/CMake checks, for ROS 2, next to `L014`–`L017`; only
    packages that declare `<build_type>`): `project()` name differs from package.xml (suggested
    rename; silent with several `project()` calls); build type without CMakeLists.txt, or
    without setup.py, setup.cfg or pyproject.toml; `<build_depend>` never found with
    `find_package()` (silent with ament_cmake_auto, `*_cmake` wrapper packages and
    `ament_export_dependencies`).

### 7. `simtime`: clocks (`src/agents/simtime.rs`)
- **Trigger:** some launch graph has more than one node, or starts a simulator.
- **Reports:**
  - `S001`: some nodes use simulated time, others wall-clock time (no simulator in that graph).
  - `S002`: a simulator is launched but a node runs on wall-clock time. With a simulator present, this replaces `S001` so the same node is not reported twice.
  - `S003` (off by default): nodes use sim time but nothing publishes `/clock`.
  - `S004`: a node launched with `use_sim_time: true` assigns a message stamp from a clock attached to no time source (`rclcpp::Clock().now()`, `rclpy.clock.Clock().now()`), `std::chrono::system_clock` or `time.time()`. Only stamps written in the node's own class (or its file, for a node without one) count, and only when `use_sim_time` is literally true in the launch graph.

### 8. `qos`: QoS compatibility (`src/agents/qos.rs`)
- **Trigger:** at least one launch graph exists.
- **Reads:** the QoS profile of every endpoint (code, presets like `SensorDataQoS`, RViz
  displays, knowledge packs) and `qos_overrides` in YAML.
- **Reports:**
  - `Q001`: RELIABLE subscription on a BEST_EFFORT publisher, so no messages arrive.
  - `Q002`: TRANSIENT_LOCAL subscription on a VOLATILE publisher.
  - `Q003`: deadline or liveliness incompatible.
  - `Q004` (info): a late joiner would miss messages.
  - `Q005`: `qos_overrides` for an endpoint that does not accept overrides, so they are silently ignored.
  - `Q006`: a node with intra-process communication (`extra_arguments=[{'use_intra_process_comms': True}]`, `<extra_arg>`, or `use_intra_process_comms(true)` in its code) has a publisher or subscription with KEEP_ALL history or depth 0, or, on Humble and older, TRANSIENT_LOCAL durability. rclcpp throws when the endpoint is created.

### 9. `nav2`: Nav2 configuration (`src/agents/nav2.rs`)
- **Trigger:** a YAML section of a Nav2 server (controller/planner/costmap/BT navigator, …).
- **Reports:**
  - `N001`: a plugin is listed without its section.
  - `N002`: unknown plugin type (typo).
  - `N003`: a frame is not in the URDF and not a standard frame.
  - `N004`: degenerate footprint.
  - `N005`: inflation radius smaller than the robot.
  - `N006`: parameter-name typo.

### 10. `security`: SROS2 (`src/agents/security.rs`)
- **Trigger:** governance or permissions files, SROS2 policies, or `ROS_SECURITY_*` in a launch environment.
- **Reports:**
  - `X001`: weak governance (unauthenticated participants allowed).
  - `X002`: overly broad grants (`*`, `<default>ALLOW`).
  - `X003`: expired permissions.
  - `X004`: a node uses an enclave that no policy defines.
  - `X005`: a node publishes or subscribes where its policy denies it.
  - `X006` (info): absolute keystore path.

### `launch`: launch arguments and parameters (`src/agents/launch.rs`)
- `A004`: a parameter gets `Command([... xacro ...])` (directly or through a variable) without `ParameterValue(..., value_type=str)`. launch_ros parses the output with `yaml.safe_load`, which fails as soon as the description contains `: `. The auto-fix wraps the command (and adds the import); it is applied automatically only when the command is written inside `parameters=[...]`, since a shared variable may be used elsewhere as plain text.

### `interfaces`: interface definitions (`src/agents/interfaces.rs`)
- **Trigger:** a `.msg`, `.srv` or `.action` file exists.
- **Reads:** the files `rosidl_generate_interfaces` lists (all of them when the list contains variables); catkin packages are skipped.
- **Reports:**
  - `I001`: field, constant or type name rosidl rejects (`myField`, `my__field`, `mode_b=1`, `bad_name.msg`). The suggested rename is never applied automatically, because code that uses the field must change too.
  - `I002`: invalid structure: `.srv`/`.action` separator count (a separator must be exactly `---`), a line without a name, a duplicate name, a constant of non-primitive type, or a bare type that is not an interface of the package (ROS 1's `Header`).

### `api`: client-library misuse (`src/agents/api.rs`)
- **Trigger:** the C++ or Python extractor recorded a misuse, or a timer has a zero period.
- **Reports:**
  - `K001`: `shared_from_this()` on the object itself in a constructor (outside lambdas): `std::bad_weak_ptr`.
  - `K002`: rclpy service callback with no `return <value>` on any path.
  - `K003`: rclpy action execute callback that never calls `succeed()`/`abort()`/`canceled()` and does not pass the goal handle on. Skipped when the server has a custom `handle_accepted_callback`.
  - `K004`: rclpy execute callback that checks `is_cancel_requested` on a server without `cancel_callback` (the default rejects every cancel).
  - `K005`: rclpy `create_publisher`/`create_subscription` without the QoS argument (TypeError).
  - `K006`: zero-period timer; skipped when the file cancels a timer (one-shot "run soon" pattern).

### `localization`: state estimation and SLAM (`src/agents/localization.rs`)
- **Reports:**
  - `H001`: robot_localization `<sensor>N_config` list that is not 15 booleans, is all false, or a sensor with both `_differential` and `_relative`.
  - `H002`: AMCL / slam_toolbox on the default base frame `base_footprint` when the single robot description has no such link and no static transform could add it.
  - `H003`: slam_toolbox `map_start_pose` with a length other than 0 or 3.

### Further checks added in 0.2.7–0.2.10
- `topics` `T006`: literal topic, service or action names that rcl rejects.
- `control` `C011` (spawner `-c` matches no manager of its graph; not when a simulator may host the manager), `C012` (Jazzy+: `robot_description` parameter the manager ignores; "waits forever" only when no graph running the manager starts robot_state_publisher), `C013` (Jazzy+: `<param name="mimic">` with mock_components or gz_ros2_control hardware).
- `tf` `F006` (robot_localization and a spawned diff_drive_controller both broadcast `odom` → `base_link`), `F007` (TransformListener created in a repeating callback, or a constructor local that dies; not when the function waits or looks up transforms itself), `F008` (`lookupTransform(…, now())` without a timeout or a preceding `canTransform`).
- `params` `P009` (`get_parameter("x")` on the node, never declared; silent for packages with dynamic or library declarations, and names that appear elsewhere in the code), `P010` (literal `declare_parameter` in a repeating callback without `has_parameter`).
- `lifecycle` `M003`: an rclcpp_lifecycle `on_activate` override that neither calls the base nor activates publishers (verified in rclcpp Humble and Jazzy: only the base activates managed entities).
- `simtime` `S005`: a sim-time node stores `now()` in its constructor.
- `packaging` `L013`: `camera_info_url` without a scheme, or a `package://` file that does not exist.
- `packaging` `L014`: an ament_cmake package that never calls `ament_package()` (or a wrapper such as `ament_auto_package()`), so the installed package is not in the ament index.
- `packaging` `L015` (info): `find_package(x REQUIRED)` outside `if(BUILD_TESTING)` for a package declared only as `<test_depend>`.
- `packaging` `L016` (info): a declared ament_cmake package with no `<buildtool_depend>` and no dependency on `ament_cmake*`.
- `packaging` `L017`: an ament_python `setup.py` that never installs the ament index marker.
- `launch` `A005`–`A007`: `LoadComposableNodes` into a container the file does not start; `ExecuteProcess(cmd=['ros2 run a b'])`; `Command(['xacro', path])` without a space.
- `urdf` `U005` (`<gazebo reference>` to no link or joint), `U006` (Jazzy+: Gazebo Classic plugins in a workspace that only launches the new Gazebo, or `ign_ros2_control`).
- `moveit` `V006` (Jazzy+: scalar `planning_plugin`; safe fix to `planning_plugins: [...]`), `nav2` `N011` (map YAML whose `image:` is missing).

`rosfix --list-rules` prints all rules; `rosfix --explain <ID>` explains one.

## Testing

| Level | Where | What it proves |
|---|---|---|
| Unit | `#[cfg(test)]` in each `src/agents/*.rs` | Each rule fires on a minimal fixture, plus negative cases (e.g. QoS overrides enabled → no `Q001`). |
| Sandbox | [`tests/agents.rs`](../crates/ros2-safety-lint/tests/agents.rs) | A realistic 7-package workspace (`bot`, `arm`, `nav`, `sec`, `tools`, `pyq`, `broken`) with a planted bug for every agent, analysed end to end from disk. |
| CLI | `tests/cli.rs` | Exit codes, text/JSON/SARIF output. |
| Mutation benchmark | `rosfix-bench` (crates/ros2-safety-mutate) | Bugs injected at real sites in real repositories. |

The sandbox tests check, for every agent:

1. **Its trigger fires** on the sandbox (`ran = yes`) and it reports every planted rule.
2. **It stays off** without its trigger: on a bare package only `packaging` runs, and there are no findings.
3. **Selection is isolated:** `--agents <id>` runs only that agent (plus `core`) and reports only its rules.
4. **No false positives** on a clean workspace (talker/listener with parameters, namespace and launch file).
5. Executor messages name inline callbacks correctly ("timer callback (lambda) sleeps").
6. **Incremental equals full** (differential test): 79 edits across every sandbox file
   (renamed identifiers, dropped lines, added lines). After each edit, the incremental
   re-analysis (cache + change event) must report exactly what a fresh full analysis reports.
   An agent that under-declares its `inputs()` fails this test; removing `Urdf` from
   `control`'s inputs was checked to fail it.

Run them, keeping the sandbox on disk to inspect it with the CLI:

```bash
ROSFIX_SANDBOX_DIR=/tmp/rosfix-sandbox cargo test -p rosfix --test agents
rosfix /tmp/rosfix-sandbox --no-ros --stats          # all agents + per-agent timing
rosfix /tmp/rosfix-sandbox --no-ros --agents qos     # one agent
rosfix /tmp/rosfix-sandbox --no-ros --print-graph    # what the resolver understood
```

Sandbox result (release build): 7 packages, 4 launch graphs, 9 nodes, 15 files parsed in about 15 ms.
All 10 agents ran and reported 38 findings (15 errors, 21 warnings, 2 info).

## Adding an agent

1. Create `src/agents/<name>.rs` with a type implementing `Agent` (`id`, `title`,
   `inputs`, `relevant`, `run`). Keep `relevant` cheap and specific: it is the agent's trigger.
   Declare in `inputs` every file kind the agent reads, including through the launch graph
   (`GRAPH_INPUTS`). Over-declaring only costs reruns; under-declaring returns stale findings.
2. Register the rules in `src/rules.rs` (id, agent, severity, summary, explanation).
3. Add it to `all_agents()` in `src/agents/mod.rs`.
4. Add unit tests in the module, a planted bug in the sandbox (`tests/agents.rs`) with its
   rules in `EXPECTED`, and keep `clean_workspace_has_no_findings` green.
