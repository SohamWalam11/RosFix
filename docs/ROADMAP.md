# rosfix roadmap: 0.3.1 to 0.3.9

Written 16 December 2026. One release per line of work, so each one can be tested and released
on its own. "Corpus" means the 2,925 cloned repositories (rosdistro and the 1,960 GitHub
repositories outside it) in `research/.cache/head`.

## Status at 0.3.1

| Area | Done | Missing |
|---|---|---|
| Node code rosfix reads | C++ (rclcpp, tree-sitter-cpp), Python (rclpy), launch XML/Python/YAML, parameter YAML, package.xml, CMake, URDF/xacro, RViz, BehaviorTree XML, SROS2 | Rust, C/micro-ROS, JS/TS, Java, C# |
| Plugin SDKs | Rust (`crates/rosfix-plugin`), Python (`sdk/python`), JS/TS (`sdk/js`), `rosfix plugin new` | Published packages (job ready in 0.3.1), C/C++, Go |
| Embedding | `ros2 rosfix`, `ros2 doctor` check, Rust library (undocumented API), browser playground in `site/` | Stable Rust API, Python `rosfix.check()`, npm WASM package |
| Editors and assistants | `rosfix lsp`, VS Code extension (Marketplace, Open VSX), `rosfix mcp` (17 tools, structured output) | MCP Registry listing (0.3.1), live tools |
| Distribution | crates.io, PyPI, Hugging Face, GitHub binaries, ghcr images, GitHub Action, pre-commit, GitLab, Dev Container | Homebrew, winget, Scoop, conda-forge, rosdistro |

## Client library usage in the corpus

Counted on 16 December 2026 (repositories with at least one match):

| Library | Pattern | Repositories |
|---|---|---:|
| rclrs (Rust) | `rclrs =` in Cargo.toml | 6 |
| rclc (C) | `#include <rclc/...>` | 21 |
| micro-ROS | `micro_ros` or `rmw_microros` in C/C++ | 35 |
| rclnodejs (JS/TS) | `"rclnodejs"` in package.json | 1 |
| rcljava (Java) | `import org.ros2.rcljava` | 7 |
| ros2_dotnet / ros2cs (C#) | `using ROS2`, `ROS2.Node`, `ros2cs` | 4 |
| rclgo (Go) | `rclgo` | 0 |
| rclcpp (C++), for scale | `#include <rclcpp/...>` | 1,188 |

These are small next to rclcpp, so every language release builds its own benchmark
from the upstream examples plus the corpus repositories that use the library.

## The bar for every new language

1. One extractor, `crates/ros2-safety-lint/src/extract/<lang>.rs`, emitting the same facts as
   `cpp.rs`: node names, declared parameters with type and default, publishers, subscriptions,
   services, clients and actions with message type and QoS, and timers with their period.
2. The existing rules work on those facts unchanged (P003 unknown parameter, topic and type
   mismatches, QoS incompatibility, unmatched remaps, L001 unknown executable).
3. Executables are found from the language's build file, so launch files that start them are
   checked.
4. **Done when:** the mutation benchmark has at least one repository per language and detects
   100% of injected faults, and every finding on the corpus repositories that use the language is
   reviewed by hand (the bar of L014 to L017).

## 0.3.1: release what is built

Admin console removed; VS Code extension on Marketplace and Open VSX; telemetry counters;
offline dashboard and `dashboard --tui`; `rosfix-plugin` SDKs published to crates.io, npm and
PyPI; MCP Registry listing. Released on 17 December 2026.

## 0.3.2: bigger knowledge packs

Packs today cover 9 upstream repositories (44 packages, 281 plugins, 65 BT nodes). 0.3.2 adds
the ROS 2 repositories launched most often in the corpus
(`research/data/s10_launch_packages.txt`): rviz, rclcpp components, ros_gz, gazebo_ros_pkgs
(Humble), gz_ros2_control, control_toolbox, image_pipeline, image_common,
pointcloud_to_laserscan, perception_pcl, laser_filters, MoveIt 2, rtabmap_ros, cartographer_ros,
topic_tools, joystick_drivers, teleop_twist_keyboard, twist_mux, realsense-ros, the Universal
Robots driver, mavros, diagnostics, imu_tools, usb_cam, velodyne, the Ouster driver,
ros_tutorials and the Nav2 TurtleBot simulation.

**Done when:** the findings on the cached corpus are compared before and after, every new
finding kind is checked by hand on a sample, and no true positive is lost.

Done: 58 upstream repositories, 4,424 findings before and after on the corpus, every changed
finding checked by hand (`research/data/s10_packs2_rerun.md`). Also in 0.3.2: the dashboard
redesign and the ecosystem integrations (`integrations/`).

## 0.3.3: the existing roadmap

Lyrical pack and `migrate --to lyrical`, then launch scope, executors, QoS, units, colcon
test/JUnit and learning from fixes (`docs/ROADMAP-0.3.3.md`).

## 0.3.4: Rust, all of it

- **rclrs extractor** (tree-sitter-rust). The API in ros2-rust/examples today:
  `Context::default_from_env()`, `context.create_basic_executor()`,
  `executor.create_node("name")`, `node.declare_parameter("x").default(v).mandatory()` (or
  `.optional()`, `.read_only()`), `node.create_publisher::<T>("topic")`,
  `node.create_subscription("topic", |msg: T| ..)`, `create_service`, `create_client`, and QoS
  through `"topic".qos(..)` options. Older rclrs (0.4) used `rclrs::create_node(&context, "name")`
  and `Node::builder`; both forms are read.
- **Executables** from `Cargo.toml` (`[[bin]]` and `src/main.rs`) in packages with
  `<build_type>ament_cargo</build_type>`, so L001 checks launch files that start Rust nodes.
- **Stable Rust library API:** `rosfix::check(path, &Options) -> Report` with typed findings,
  documented on docs.rs and covered by semver from 0.3.4 on.
- **Go plugin SDK** (TinyGo, `wasip2`): `rosfix plugin new --lang go`, one example plugin built in
  CI. Moved here from 0.3.9.
- **Homebrew tap, winget and Scoop**, generated from the release workflow (cargo-dist or
  hand-written manifests), with `brew install`, `winget install` and `scoop install` tested in CI.
- Benchmark: ros2-rust/examples plus the 6 corpus repositories that use rclrs.

## 0.3.5: C and micro-ROS, all of it

- **rclc extractor** (tree-sitter-c): `rclc_node_init_default(&node, "name", "ns", &support)`,
  `rclc_publisher_init_default` / `_best_effort` / `_custom` (QoS from the variant),
  `rclc_subscription_init_*`, `rclc_service_init_*`, `rclc_client_init_*`,
  `rclc_timer_init_default` / `default2` with `RCL_MS_TO_NS(..)` periods, and parameters from
  `rclc_add_parameter(&server, "name", RCLC_PARAMETER_INT)`.
- **micro-ROS checks:** firmware QoS against the agent-side endpoints in launch files (a
  best-effort firmware publisher and a reliable subscriber never connect); entity counts against
  the static limits in `colcon.meta` (`RMW_UXRCE_MAX_PUBLISHERS` and the rest), which fail only at
  runtime on the device; topic names with the agent's namespace.
- **conda-forge recipe** (staged-recipes, rattler-build), so RoboStack users can install rosfix
  with `conda install -c conda-forge rosfix`.
- Benchmark: rclc_examples, micro-ROS demos and the 21 rclc / 35 micro-ROS corpus repositories.

## 0.3.6: C and C++ plugins, and rosdistro

- **C/C++ plugin SDK** (wasi-sdk, wit-bindgen C bindings): a header for the plugin interface,
  `rosfix plugin new --lang c` and `--lang cpp`, one catalog plugin that passes
  `rosfix plugin test`.
- **bloom release into rosdistro** with the `cargo` build type (bloom 0.14.4 and later):
  `package.xml`, a ros2-gbp release repository and a rosdistro pull request, so
  `apt install ros-jazzy-rosfix` works and rosfix is listed on ROS Index. A prerelease build
  first.

## 0.3.7: JavaScript and TypeScript, all of it

- **rclnodejs extractor** (tree-sitter-javascript and tree-sitter-typescript):
  `rclnodejs.createNode("name")` and `new rclnodejs.Node("name")`,
  `node.createPublisher("pkg/msg/Type", "topic", options)`, `createSubscription`,
  `createService`, `createClient`, `createTimer(period, cb)` and `declareParameter(..)`.
- **Executables** from package.json `bin` and the launch files that run `node` scripts.
- **npm package of the browser build:** the WASM checker from `site/` as an npm package, so web
  tools and CI dashboards can run checks without the binary.
- Benchmark: the rclnodejs examples plus the corpus repository that uses it.

## 0.3.8: Java and C#

- **rcljava extractor** (tree-sitter-java): `RCLJava.createNode("name")`,
  `node.createPublisher(Type.class, "topic")`, `createSubscription`, timers and parameters.
- **ros2_dotnet / ros2cs extractor** (tree-sitter-c-sharp): `RCLdotnet.CreateNode("name")`,
  `node.CreatePublisher<T>("topic")`, `CreateSubscription<T>` and the ros2cs equivalents.
- Both client libraries are inactive upstream (rcljava last changed September 2022,
  ros2_dotnet December 2024), so these extractors read the API as it stands.
- Benchmark: the upstream examples plus the 7 rcljava and 4 C# corpus repositories.

## 0.3.9: Python API

- `import rosfix; rosfix.check(path)` returning typed findings, through PyO3 in the existing
  wheel, instead of running the binary.

## 0.4

Live read-only MCP tools (read `/rosgraph` and a bag and compare them with the static graph) and
the MCP 2026-07-28 features (`server/discover`, stateless Streamable HTTP, resources).
