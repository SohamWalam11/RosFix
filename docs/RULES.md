# rosfix rules

Generated from `crates/ros2-safety-lint/src/rules.rs`; do not edit by hand. `rosfix --explain ID` prints one rule.

| Rule | Name | Agent | Severity | On by default |
|---|---|---|---|---|
| [R001](#r001) | unparsable-file | core | info | yes |
| [P001](#p001) | params-unmatched-node-key | params | warning | yes |
| [P002](#p002) | params-missing-ros-parameters | params | error | yes |
| [P003](#p003) | params-undeclared | params | warning | yes |
| [P004](#p004) | params-type-mismatch | params | error | yes |
| [P005](#p005) | params-required-missing | params | warning | yes |
| [P006](#p006) | params-constraint-violated | params | error | yes |
| [P007](#p007) | params-renamed-in-distro | params | warning | yes |
| [P009](#p009) | params-read-undeclared | params | error | yes |
| [P010](#p010) | params-declared-in-callback | params | error | yes |
| [P008](#p008) | params-conflict | params | warning | yes |
| [T001](#t001) | topic-near-miss | topics | warning | yes |
| [T002](#t002) | topic-unused-remap | topics | warning | yes |
| [T003](#t003) | topic-type-conflict | topics | error | yes |
| [T004](#t004) | topic-absolute-in-namespace | topics | info | yes |
| [T005](#t005) | topic-no-publisher | topics | info | no |
| [T006](#t006) | topic-name-invalid | topics | error | yes |
| [E001](#e001) | executor-blocking-wait | executor | error | yes |
| [E002](#e002) | executor-sleep-in-callback | executor | warning | yes |
| [E003](#e003) | executor-handle-dropped | executor | error | yes |
| [E004](#e004) | executor-cross-node-deadlock | executor | error | yes |
| [C001](#c001) | control-unknown-joint | control | error | yes |
| [C002](#c002) | control-missing-interface | control | error | yes |
| [C003](#c003) | control-unknown-type | control | warning | yes |
| [C004](#c004) | control-config-mismatch | control | warning | yes |
| [C005](#c005) | control-joint-not-in-urdf | control | error | yes |
| [C006](#c006) | control-missing-hardware-plugin | control | error | yes |
| [C007](#c007) | control-spawned-not-defined | control | error | yes |
| [C008](#c008) | control-defined-not-spawned | control | warning | yes |
| [C009](#c009) | control-param-constraint | control | error | yes |
| [C010](#c010) | control-update-rate | control | warning | yes |
| [C013](#c013) | control-mimic-parameter | control | warning | yes |
| [C011](#c011) | control-spawner-unknown-manager | control | error | yes |
| [C012](#c012) | control-robot-description-parameter | control | warning | yes |
| [L001](#l001) | launch-unknown-executable | packaging | error | yes |
| [L002](#l002) | package-missing-dependency | packaging | warning | yes |
| [L003](#l003) | python-setup-cfg | packaging | error | yes |
| [L004](#l004) | package-uninstalled-files | packaging | warning | yes |
| [L005](#l005) | launch-missing-file | packaging | error | yes |
| [L006](#l006) | component-macro-missing | packaging | error | yes |
| [L007](#l007) | interfaces-not-generated | packaging | warning | yes |
| [L008](#l008) | interfaces-group-missing | packaging | error | yes |
| [L009](#l009) | package-unknown-rosdep-key | packaging | warning | yes |
| [L010](#l010) | component-library-not-installed | packaging | error | yes |
| [L011](#l011) | install-source-missing | packaging | error | yes |
| [L012](#l012) | python-subpackage-not-installed | packaging | warning | yes |
| [L013](#l013) | camera-info-url-invalid | packaging | warning | yes |
| [L014](#l014) | ament-package-missing | packaging | warning | yes |
| [L015](#l015) | test-dependency-required | packaging | info | yes |
| [L016](#l016) | buildtool-missing | packaging | info | yes |
| [L017](#l017) | python-package-not-indexed | packaging | warning | yes |
| [L018](#l018) | cmake-project-name-mismatch | packaging | error | yes |
| [L019](#l019) | build-file-missing | packaging | error | yes |
| [L020](#l020) | unconfigured-build-depend | packaging | info | yes |
| [S001](#s001) | simtime-mixed | simtime | warning | yes |
| [S002](#s002) | simtime-missing-with-simulator | simtime | warning | yes |
| [S003](#s003) | simtime-no-clock | simtime | info | no |
| [S005](#s005) | simtime-now-in-constructor | simtime | warning | yes |
| [S004](#s004) | simtime-wall-clock-stamp | simtime | warning | yes |
| [Q001](#q001) | qos-reliability-incompatible | qos | error | yes |
| [Q002](#q002) | qos-durability-incompatible | qos | error | yes |
| [Q003](#q003) | qos-deadline-liveliness-incompatible | qos | error | yes |
| [Q004](#q004) | qos-late-joiner | qos | info | yes |
| [Q005](#q005) | qos-override-ignored | qos | warning | yes |
| [Q006](#q006) | qos-intra-process-incompatible | qos | error | yes |
| [N001](#n001) | nav2-plugin-section-missing | nav2 | error | yes |
| [N002](#n002) | nav2-unknown-plugin | nav2 | warning | yes |
| [N003](#n003) | nav2-unknown-frame | nav2 | warning | yes |
| [N004](#n004) | nav2-footprint | nav2 | error | yes |
| [N005](#n005) | nav2-inflation-too-small | nav2 | warning | yes |
| [N006](#n006) | nav2-unknown-param | nav2 | warning | yes |
| [N011](#n011) | nav2-map-image-missing | nav2 | error | yes |
| [N008](#n008) | nav2-plugin-renamed | nav2 | error | yes |
| [N009](#n009) | nav2-bt-unknown-node | nav2 | warning | yes |
| [N010](#n010) | nav2-bt-unknown-subtree | nav2 | error | yes |
| [A001](#a001) | launch-arg-undeclared | launch | warning | yes |
| [A002](#a002) | launch-arg-unused | launch | info | yes |
| [A003](#a003) | launch-duplicate-node | launch | warning | yes |
| [A005](#a005) | launch-unknown-container | launch | error | yes |
| [A006](#a006) | launch-execute-process-spaces | launch | error | yes |
| [A007](#a007) | launch-command-joined | launch | error | yes |
| [A004](#a004) | launch-description-parsed-as-yaml | launch | warning | yes |
| [D001](#d001) | net-domain-id-invalid | network | error | yes |
| [D002](#d002) | net-rmw-unknown | network | error | yes |
| [D003](#d003) | net-dds-config-missing | network | error | yes |
| [D004](#d004) | net-localhost-only-deprecated | network | info | yes |
| [D005](#d005) | net-zenoh-value-invalid | network | warning | yes |
| [M001](#m001) | lifecycle-unmanaged-node | lifecycle | warning | yes |
| [M003](#m003) | lifecycle-publisher-not-activated | lifecycle | error | yes |
| [M002](#m002) | lifecycle-unknown-managed-node | lifecycle | error | yes |
| [F001](#f001) | tf-two-parents | tf | error | yes |
| [F002](#f002) | tf-static-arguments | tf | error | yes |
| [F003](#f003) | tf-leading-slash | tf | error | yes |
| [F004](#f004) | tf-unknown-frame | tf | warning | yes |
| [F005](#f005) | tf-cycle | tf | error | yes |
| [F007](#f007) | tf-listener-lifetime | tf | error | yes |
| [F008](#f008) | tf-lookup-now-without-timeout | tf | warning | yes |
| [F006](#f006) | tf-odom-published-twice | tf | error | yes |
| [X001](#x001) | sros2-governance-weak | security | warning | yes |
| [X002](#x002) | sros2-permissions-broad | security | warning | yes |
| [X003](#x003) | sros2-permissions-expired | security | error | yes |
| [X004](#x004) | sros2-enclave-unknown | security | warning | yes |
| [X005](#x005) | sros2-policy-graph-mismatch | security | warning | yes |
| [X006](#x006) | sros2-keystore-absolute-path | security | info | yes |
| [V001](#v001) | moveit-kinematics-unknown-group | moveit | error | yes |
| [V002](#v002) | moveit-joint-limits-unknown-joint | moveit | warning | yes |
| [V003](#v003) | moveit-joint-limit-integer | moveit | error | yes |
| [V004](#v004) | moveit-srdf-unknown-name | moveit | error | yes |
| [V006](#v006) | moveit-planning-plugin-scalar | moveit | error | yes |
| [V005](#v005) | moveit-controller-undefined | moveit | warning | yes |
| [U001](#u001) | urdf-model-rejected | urdf | error | yes |
| [U002](#u002) | urdf-inertia-invalid | urdf | warning | yes |
| [U003](#u003) | urdf-mesh-missing | urdf | error | yes |
| [U005](#u005) | urdf-gazebo-unknown-reference | urdf | warning | yes |
| [U006](#u006) | urdf-simulator-plugin-unavailable | urdf | error | yes |
| [U004](#u004) | urdf-joint-limit-range | urdf | warning | yes |
| [O001](#o001) | ros1-launch-file | ros1 | warning | yes |
| [O002](#o002) | ros1-client-library | ros1 | warning | yes |
| [O003](#o003) | ros1-catkin-package | ros1 | warning | yes |
| [I001](#i001) | interface-name-invalid | interfaces | error | yes |
| [I002](#i002) | interface-structure-invalid | interfaces | error | yes |
| [H001](#h001) | localization-sensor-config | localization | error | yes |
| [H002](#h002) | localization-default-base-frame | localization | warning | yes |
| [H003](#h003) | slam-start-pose | localization | error | yes |
| [K001](#k001) | api-shared-from-this-in-constructor | api | error | yes |
| [K002](#k002) | api-service-callback-no-return | api | error | yes |
| [K003](#k003) | api-action-no-terminal-state | api | warning | yes |
| [K004](#k004) | api-action-cancel-rejected | api | warning | yes |
| [K005](#k005) | api-missing-qos | api | error | yes |
| [K006](#k006) | api-timer-zero-period | api | warning | yes |
| [G001](#g001) | gz-bridge-unsupported-pair | gzbridge | error | yes |
| [G002](#g002) | gz-bridge-config-invalid | gzbridge | error | yes |
| [G003](#g003) | gz-bridge-argument-invalid | gzbridge | error | yes |
| [G004](#g004) | gz-bridge-unknown-key | gzbridge | warning | yes |
| [G005](#g005) | gz-bridge-direction | gzbridge | warning | yes |
| [W001](#w001) | plugin-finding | plugins | warning | yes |
| [W002](#w002) | plugin-failed | plugins | error | yes |
| [W003](#w003) | plugin-log | plugins | info | no |
| [W004](#w004) | custom-rule | custom | warning | yes |

## R001

`unparsable-file` (core, info)

A ROS-relevant file could not be parsed, so it was not analysed.

rosfix skips files it cannot parse instead of guessing. Fix the syntax error (or exclude the file) so the other checks can see its contents.

## P001

`params-unmatched-node-key` (params, warning)

A node key in a parameter file matches no node that loads the file, so its values are silently dropped.

ROS 2 matches parameter-file keys against each node's fully-qualified name (namespace included). A key such as `controller_server` does not match `/robot1/controller_server`. Use the exact fully-qualified name, a wildcard such as `/**`, or fix the node name.

## P002

`params-missing-ros-parameters` (params, error)

A node section in a parameter file has no `ros__parameters` level, so none of its values are applied.

Every node section must contain a `ros__parameters:` mapping (two underscores). Values placed directly under the node key, or under a misspelled key, are ignored without an error.

## P003

`params-undeclared` (params, warning)

A parameter is set for a node that never declares it, so the value is silently ignored.

Since Dashing, ROS 2 only applies overrides for parameters that the node declares (unless it opts into undeclared parameters). This is usually a typo or a parameter that was renamed in the code.

## P004

`params-type-mismatch` (params, error)

A parameter value's type differs from the type the node declares; the node will throw at startup.

`declare_parameter("x", 1.0)` declares a double. Overriding it with `x: 1` (an integer) raises an invalid-type error at runtime. Write `1.0`.

## P005

`params-required-missing` (params, warning)

A node declares a parameter without a default, but no launch source provides a value.

Declaring a statically typed parameter without a default (e.g. `declare_parameter<double>("x")`) throws when no override is supplied.

## P006

`params-constraint-violated` (params, error)

A parameter value violates a constraint the node declares (range, bound, allowed values, size); the node throws at startup.

rclcpp checks overrides against a `ParameterDescriptor`'s `floating_point_range`/`integer_range` when the parameter is declared, and generate_parameter_library checks its `validation:` rules (`bounds<>`, `gt<>`, `lt_eq<>`, `one_of<>`, `not_empty<>`, `size_lt<>`, `fixed_size<>`, …). rosfix also reads guards the node writes itself, such as `rate_ = declare_parameter("rate", 10.0); if (rate_ <= 0.0) throw …;`, which require `rate > 0`. A violating value raises an exception and the node exits.

## P007

`params-renamed-in-distro` (params, warning)

A parameter is not declared by an installed node in this ROS distribution, but is in another one: it was renamed or removed.

Parameter names of packages such as Nav2 and ros2_controllers change between releases (rosfix knows them per distribution from its knowledge packs). A configuration written for another release silently loses these values.

## P009

`params-read-undeclared` (params, error)

Node code reads a parameter it never declares; `get_parameter` throws ParameterNotDeclaredException.

Since Dashing a parameter must be declared before it is read. `get_parameter("x")` in rclcpp and `self.get_parameter('x')` in rclpy throw ParameterNotDeclaredException for an undeclared name, often because the declaration was renamed or only exists in a launch file's YAML. Reported only when every declaration of the package is known (no dynamic names, plugins or automatic declaration), for classes deriving directly from Node.

## P010

`params-declared-in-callback` (params, error)

`declare_parameter` is called inside a subscription, timer or service callback.

The first call declares the parameter; every later call throws ParameterAlreadyDeclaredException and the callback aborts. Inside a parameter callback, declaring throws ParameterModifiedInCallbackException at once. Declare parameters once in the constructor (or `on_configure`), or guard the call with `has_parameter`.

## P008

`params-conflict` (params, warning)

Two parameters of one node contradict each other, so the node ignores one of them or misbehaves.

Each value is valid on its own, but together they are not: for example robot_localization requires map_frame, odom_frame and base_link_frame to differ, and a Nav2 costmap with a footprint never uses robot_radius. Only constraints that the node's own code enforces are checked; unset parameters take their declared defaults.

## T001

`topic-near-miss` (topics, warning)

A subscription has no matching publisher, but a publisher exists on a very similar name.

After namespaces and remaps are applied, the two endpoints use different names, so they never connect. Typical causes: a typo, a missing/extra namespace, or an absolute name (`/scan`) inside a namespaced node.

## T002

`topic-unused-remap` (topics, warning)

A remapping rule does not match any name the node uses, so it has no effect.

Remaps are matched against the node's fully expanded names. A remap of a name the node never uses is silently ignored.

## T003

`topic-type-conflict` (topics, error)

The same topic is used with different message types.

Endpoints with different types on one topic never exchange data and produce type-mismatch warnings at runtime.

## T004

`topic-absolute-in-namespace` (topics, info)

A node launched in a namespace uses an absolute topic name, which escapes the namespace.

Names starting with `/` ignore the node's namespace. In multi-robot setups this makes several robots share one topic. Prefer relative names.

## T005

`topic-no-publisher` (topics, info, off by default)

A subscription has no publisher anywhere in the analysed launch graph.

Only reported when every node in the launch graph could be resolved to source code (closed world). External tools (RViz, rosbag, drivers on other machines) may still publish it.

## T006

`topic-name-invalid` (topics, error)

A topic, service or action name written in the code is not a valid ROS 2 name; the node throws when it creates the endpoint.

rcl validates every name when the publisher, subscription, service or action is created: only letters, digits, `_`, `/`, `~`, `{` and `}` are allowed; no part may start with a digit; the name must not end with `/` or contain `//`; `~` may only come first and must be followed by `/`; braces must balance. ROS 1 accepted some of these, so ported code and names with spaces or `-` fail with "topic name token must not start with a number" or "must not contain characters other than alphanumerics".

## E001

`executor-blocking-wait` (executor, error)

A callback blocks waiting for a result that can only be delivered by the same executor thread: the node deadlocks.

Waiting on a service/action future (or spinning) inside a callback blocks the executor that must deliver the response. Use an async request with a response callback, or put the client in a separate callback group and use a MultiThreadedExecutor.

## E002

`executor-sleep-in-callback` (executor, warning)

A callback sleeps, stalling every other callback on the same executor thread.

Use a timer instead of sleeping inside a callback.

## E003

`executor-handle-dropped` (executor, error)

A subscription, timer, service or parameter callback is created, but the returned handle is not kept, so the callback never runs.

rclcpp's node and callback groups hold only weak references to what `create_subscription`, `create_wall_timer`, `create_timer`, `create_service` and `add_on_set_parameters_callback` (and the other parameter-callback registrations) return. When the returned shared pointer is discarded, or kept only in a local variable of a function that returns (such as the constructor), the object is destroyed and its callback is never called. Nothing is logged: the node starts and looks healthy but never reacts. Store the pointer in a member variable. rclpy keeps its own references, so Python is not affected.

## E004

`executor-cross-node-deadlock` (executor, error)

Two nodes call each other's services synchronously from callbacks, so each waits for the other forever.

Node A's callback blocks on a service of node B (a future `.get()` or rclpy `call()`), and the callback serving it in B blocks on a service of A that only the blocked part of A can serve: a single-threaded executor, or the same mutually exclusive callback group. Each node looks correct on its own, so a single-node check (E001) cannot see it. rosfix follows the launch graph to see which nodes run together and what their service names resolve to after namespaces and remaps. Make one of the calls asynchronous, or serve the service from a separate callback group on a MultiThreadedExecutor.

## C001

`control-unknown-joint` (control, error)

A controller is configured with a joint that no `<ros2_control>` block declares.

The controller fails to activate because the controller manager cannot find the joint's interfaces.

## C002

`control-missing-interface` (control, error)

A controller needs a command/state interface the hardware does not export.

For example a velocity controller on a joint that only declares a position command interface: activation fails with `command interface does not exist`.

## C003

`control-unknown-type` (control, warning)

A controller `type` looks like a typo of a known controller plugin.

The controller manager cannot load a plugin whose lookup name does not exist.

## C004

`control-config-mismatch` (control, warning)

Controller configuration is inconsistent between the controller manager and the controller's own section.

Either a controller is listed in `controller_manager` without its own parameter section, or a section exists for a controller with no type.

## C005

`control-joint-not-in-urdf` (control, error)

A `<ros2_control>` joint does not exist in the robot description.

Every joint in a `<ros2_control>` tag must exist as a URDF `<joint>` (enforced since Jazzy).

## C006

`control-missing-hardware-plugin` (control, error)

A `<ros2_control>` block has no hardware plugin.

The resource manager cannot load hardware without `<hardware><plugin>…</plugin></hardware>`.

## C007

`control-spawned-not-defined` (control, error)

A spawner starts a controller that its controller manager does not define.

`spawner` loads a controller by name; without `<name>.type` in the controller manager's parameters (or `--param-file` / `--controller-type` on the spawner) loading fails and the controller never runs.

## C008

`control-defined-not-spawned` (control, warning)

A controller is configured for a controller manager, but no spawner in the workspace starts it.

Configuring a controller does not load it: some spawner (or service call) must load and activate it. Usually the name is missing from a spawner, or a spawner has a typo.

## C009

`control-param-constraint` (control, error)

A controller parameter violates a validator of the controller's parameter specification.

ros2_controllers declare their parameters with generate_parameter_library; values outside `validation:` rules (`gt<>`, `bounds<>`, `one_of<>`, `not_empty<>`, …) make the controller fail in `on_configure`, so it is never activated.

## C010

`control-update-rate` (control, warning)

A controller's `update_rate` is higher than the controller manager's, or does not divide it.

The controller manager calls controllers from its own loop: a controller cannot run faster than `controller_manager.update_rate`, and a rate that does not divide it is only approximated (the manager skips cycles). Use a divisor of the manager's rate.

## C013

`control-mimic-parameter` (control, warning)

On Jazzy and later, a `<ros2_control>` joint uses the old `<param name="mimic">`, which is no longer read.

Since Jazzy the resource manager takes mimic joints from the URDF `<mimic>` tag only. A `mimic`/`multiplier` parameter inside the `<ros2_control>` joint is ignored, so the joint (typically a gripper finger) no longer follows its leader. Declare `<mimic joint="…" multiplier="…"/>` in the URDF joint and give the mimic joint no command interface.

## C011

`control-spawner-unknown-manager` (control, error)

A spawner addresses a controller manager that its launch graph does not run.

`spawner` calls the services of the manager named by `-c`/`--controller-manager` (default `controller_manager`, resolved in the spawner's namespace). When that name matches no `ros2_control_node` of the launch graph, typically because the manager runs in a namespace, the spawner prints "waiting for service /controller_manager/list_controllers" and times out, and no controller starts. Not reported when a simulator (whose plugin may host the manager) or an unreadable include is part of the graph.

## C012

`control-robot-description-parameter` (control, warning)

On Jazzy and later, `robot_description` is passed to the controller manager as a parameter, which it no longer reads.

Since Jazzy the controller manager gets the robot description only from the `robot_description` topic (relative to its namespace), published by robot_state_publisher. The parameter is ignored. When no robot_state_publisher runs in the manager's namespace, the manager waits forever and never loads the hardware or its controllers.

## L001

`launch-unknown-executable` (packaging, error)

A launch file starts an executable that the package does not build or install.

`ros2 launch` fails with `executable not found`. Check the name against `add_executable`/`install(TARGETS …)` or `console_scripts`.

## L002

`package-missing-dependency` (packaging, warning)

A package uses another ROS package that is not declared in package.xml.

Builds may pass locally but break on clean machines, in CI, or for binary releases.

## L003

`python-setup-cfg` (packaging, error)

An ament_python package installs console scripts but `setup.cfg` does not put them in `lib/<package>`.

Without `[install] install_scripts=$base/lib/<pkg>` (and the matching `[develop]` entry) `ros2 run`/`ros2 launch` cannot find the executables.

## L004

`package-uninstalled-files` (packaging, warning)

Launch or config files exist but are never installed into the package's share directory.

`ros2 launch <pkg> <file>` and `get_package_share_directory()` only see installed files.

## L005

`launch-missing-file` (packaging, error)

A launch file references a parameter/description file that does not exist.

The path resolves to a file that is not present in the package.

## L006

`component-macro-missing` (packaging, error)

A class is registered as a component in CMake, but no source file registers it with `RCLCPP_COMPONENTS_REGISTER_NODE`.

`rclcpp_components_register_nodes` only adds the class name to the ament index; the class loader also needs the factory that `RCLCPP_COMPONENTS_REGISTER_NODE(<class>)` creates in the library. Without it, loading the component fails.

## L007

`interfaces-not-generated` (packaging, warning)

Interface files and `rosidl_generate_interfaces` disagree: a `.msg`/`.srv`/`.action` file is not generated, or a listed file does not exist.

Only files listed in `rosidl_generate_interfaces` get C++/Python code; a missing one breaks every package that uses the type, and a listed file that does not exist fails CMake configuration.

## L008

`interfaces-group-missing` (packaging, error)

A package generates interfaces but is not a member of `rosidl_interface_packages`.

rosidl requires `<member_of_group>rosidl_interface_packages</member_of_group>` in package.xml of every package that calls `rosidl_generate_interfaces`; CMake configuration fails without it.

## L009

`package-unknown-rosdep-key` (packaging, warning)

A package.xml dependency is not a rosdep key, a released package of the ROS distribution, or a workspace package.

`rosdep install --from-paths src` fails with `Cannot locate rosdep definition for [x]`, so the workspace cannot be set up on a fresh machine or in CI. Usually a typo, a renamed package, or a dependency that only exists in another workspace (then add it there or use `--skip-keys`). Checked against rosdistro and rosdep keys embedded per distribution.

## L010

`component-library-not-installed` (packaging, error)

A library whose classes are registered as components is never installed.

The component index points at the library, but without `install(TARGETS <lib> …)` it only exists in the build space: loading the component from the install space fails (it may still work with `--symlink-install` or from the build tree, which hides the bug).

## L011

`install-source-missing` (packaging, error)

An install(FILES|PROGRAMS|DIRECTORY …) rule names a path that does not exist.

CMake fails the install step with "file INSTALL cannot find", so `colcon build` fails for the package (often only after a file was renamed or a directory removed). Only literal paths are checked; paths built from variables rosfix cannot expand, generator expressions and OPTIONAL rules are skipped.

## L012

`python-subpackage-not-installed` (packaging, warning)

setup.py lists its packages by hand and leaves out a subpackage that exists.

setuptools installs exactly the packages listed in `packages=`. A subpackage (a directory with `__init__.py`) missing from the list is not installed, so `import pkg.sub` fails from the install space while it works from the source tree. `find_packages()` lists them automatically.

## L013

`camera-info-url-invalid` (packaging, warning)

A `camera_info_url` cannot be loaded: it has no `file://` or `package://` scheme, or names a file the package does not have.

camera_info_manager accepts only `file:///absolute/path.yaml` and `package://<pkg>/<path>.yaml`. Anything else, or a missing file, makes the camera driver log a warning and publish `camera_info` without calibration, so rectification and depth are silently wrong. Only literal values are checked; absolute `file://` paths depend on the target machine and are not.

## L014

`ament-package-missing` (packaging, warning)

An ament_cmake package never calls `ament_package()`, so the installed package is invisible to `ros2 run`, `ros2 launch` and `FindPackageShare`.

`ament_package()` registers the package in the ament resource index and installs its package.xml and CMake configuration. Without it, build and install succeed, but `ros2 pkg list` omits the package and launch files fail with "package not found". Not reported when CMakeLists.txt includes other CMake files or subdirectories, which may make the call.

## L015

`test-dependency-required` (packaging, info)

CMakeLists.txt requires a package outside `if(BUILD_TESTING)` that package.xml declares only as `<test_depend>`.

Builds without test dependencies (the ROS build farm's binary jobs, `rosdep install` with test dependencies skipped) install only what package.xml declares for building, so `find_package(x REQUIRED)` works only while another dependency happens to bring `x` along; when it stops doing so, configuration fails. Move the call into `if(BUILD_TESTING)`, or declare the package with `<build_depend>` or `<depend>`. Reported as information: in the field review every case was still satisfied transitively.

## L016

`buildtool-missing` (packaging, info)

An ament_cmake package declares no build tool and no dependency on `ament_cmake`.

colcon reads the build type from `<export><build_type>`, so a local build works. rosdep and bloom install what package.xml declares. With no `<buildtool_depend>` and no `ament_cmake*` dependency, the package configures only while another dependency happens to bring `ament_cmake`; declare `<buildtool_depend>ament_cmake</buildtool_depend>`. Only packages that declare `ament_cmake` as their build type are checked. Reported as information: in the field review every case was still satisfied transitively.

## L017

`python-package-not-indexed` (packaging, warning)

An ament_python package does not install its ament index marker, so `ros2 run`, `ros2 launch` and `FindPackageShare` cannot find it.

An ament_python package registers itself by installing `resource/<package>` to `share/ament_index/resource_index/packages` through `data_files` in setup.py. Without that entry the package installs, but ROS 2 tools report it as not found. Add `('share/ament_index/resource_index/packages', ['resource/' + package_name])` to `data_files`, with an empty file `resource/<package>`.

## L018

`cmake-project-name-mismatch` (packaging, error)

The CMake `project()` name of an ament_cmake package differs from its package.xml `<name>`.

`ament_package()` registers the package under `PROJECT_NAME` and installs to `share/${PROJECT_NAME}`, so `ros2 run`, `ros2 launch` and `get_package_share_directory()` look for a package that is not there. catkin_lint reports the same mismatch for ROS 1.

## L019

`build-file-missing` (packaging, error)

The package.xml build type has no build file: ament_cmake or cmake without CMakeLists.txt, ament_python without setup.py.

colcon picks the build tool from `<build_type>` and fails on the package when its build file is missing.

## L020

`unconfigured-build-depend` (packaging, info)

A `<build_depend>` on a ROS package that CMakeLists.txt never finds with `find_package()`.

The dependency is installed before the build but nothing uses it: either the `find_package()` is missing (and headers come in by accident through another package), or the dependency is stale. catkin_lint calls this an unconfigured build_depend.

## S001

`simtime-mixed` (simtime, warning)

Nodes in one launch graph disagree on `use_sim_time`.

Mixing simulated and wall-clock time produces tf `extrapolation into the future/past` errors and stalled timers.

## S002

`simtime-missing-with-simulator` (simtime, warning)

A simulator is launched but some nodes do not use simulated time.

When a simulator publishes `/clock`, every node should set `use_sim_time: true`.

## S003

`simtime-no-clock` (simtime, info, off by default)

Nodes use simulated time but nothing in the launch graph publishes `/clock`.

Time stays at zero until a clock source (simulator or bag with --clock) runs.

## S005

`simtime-now-in-constructor` (simtime, warning)

A node launched with `use_sim_time: true` stores `now()` in its constructor, before any `/clock` message has arrived.

With simulated time the node's clock reads 0 until the first `/clock` message arrives, which is after construction. A start time or deadline taken in the constructor is therefore 0, so elapsed times and timeouts computed from it are wrong (often huge). Take the time in the first callback that needs it, or wait for the clock to start.

## S004

`simtime-wall-clock-stamp` (simtime, warning)

A node launched with `use_sim_time: true` stamps messages with the wall clock.

Only the node's own clock (`now()`, `get_clock()->now()`, `self.get_clock().now()`) follows `/clock`. A clock built on the spot (`rclcpp::Clock().now()`, `rclpy.clock.Clock().now()`, even with `RCL_ROS_TIME`) is attached to no time source and reads system time, as do `std::chrono::system_clock` and `time.time()`. Its stamps are decades ahead of simulated time (which starts near zero), so tf2 reports "Lookup would require extrapolation into the future", message filters drop the messages, and Nav2 and RViz ignore them.

## Q001

`qos-reliability-incompatible` (qos, error)

A RELIABLE subscription is connected to a BEST_EFFORT publisher: no messages are delivered.

DDS requires offered reliability ≥ requested. Make the subscription BEST_EFFORT (e.g. `SensorDataQoS`) or the publisher RELIABLE.

## Q002

`qos-durability-incompatible` (qos, error)

A TRANSIENT_LOCAL subscription is connected to a VOLATILE publisher: no messages are delivered.

DDS requires offered durability ≥ requested.

## Q003

`qos-deadline-liveliness-incompatible` (qos, error)

Publisher and subscription deadline or liveliness settings are incompatible.

The offered deadline must be ≤ the requested deadline; the offered liveliness kind must be ≥ requested and its lease ≤ requested.

## Q004

`qos-late-joiner` (qos, info)

A VOLATILE subscription listens to a latched (TRANSIENT_LOCAL) topic and will miss messages published before it started.

Topics such as `/map` and `/robot_description` are published once. Subscribe with TRANSIENT_LOCAL durability.

## Q005

`qos-override-ignored` (qos, warning)

A `qos_overrides` parameter targets an endpoint that does not accept QoS overrides, so it is ignored.

QoS overrides only apply when the publisher/subscription is created with `QosOverridingOptions`. Otherwise the YAML silently has no effect — the code's QoS wins.

## Q006

`qos-intra-process-incompatible` (qos, error)

A node runs with intra-process communication, but one of its publishers or subscriptions uses a QoS that intra-process does not support.

With `use_intra_process_comms` (a component container's `extra_arguments`, or `NodeOptions().use_intra_process_comms(true)`), rclcpp requires KEEP_LAST history with a depth above 0, and up to Humble also VOLATILE durability. Otherwise creating the endpoint throws `std::invalid_argument` ("intraprocess communication ... allowed only with keep last history qos policy"), and the component fails to load. Durability is checked only when the distribution is known.

## N001

`nav2-plugin-section-missing` (nav2, error)

A plugin listed in a Nav2 plugin list has no parameter section defining it.

Each name in e.g. `controller_plugins` or a costmap's `plugins` needs a sibling section with a `plugin:` type.

## N002

`nav2-unknown-plugin` (nav2, warning)

A Nav2 `plugin:` type looks like a typo of a known plugin.

pluginlib cannot load an unknown lookup name; the server fails to configure.

## N003

`nav2-unknown-frame` (nav2, warning)

A Nav2 frame parameter names a frame that does not exist in the robot description.

tf lookups for the frame will fail at runtime.

## N004

`nav2-footprint` (nav2, error)

A costmap footprint is empty, degenerate, or has a non-positive robot radius.

Collision checking uses the footprint; an invalid one makes the robot effectively a point.

## N005

`nav2-inflation-too-small` (nav2, warning)

The inflation radius is smaller than the robot's footprint radius.

Planned paths can then hug obstacles closer than the robot is wide.

## N006

`nav2-unknown-param` (nav2, warning)

A Nav2 parameter name looks like a typo of a known parameter for that plugin.

Unknown names are ignored, so the intended setting never applies.

## N011

`nav2-map-image-missing` (nav2, error)

A map server's map YAML names an image file that does not exist.

map_server reads `yaml_filename`, then loads the `image:` it names, relative to the YAML file. A missing image (often a renamed `.pgm` or a map copied without it) fails map loading, so the map server does not activate and lifecycle bringup stops.

## N008

`nav2-plugin-renamed` (nav2, error)

A Nav2 plugin name does not exist in this ROS distribution but does in another (or is a known pre-Humble name): it was renamed or removed.

pluginlib cannot load the class (`class … does not exist`), so the server fails to configure and lifecycle bringup aborts. Configurations copied from tutorials for another release are the usual cause, e.g. AMCL `robot_model_type: differential` instead of `nav2_amcl::DifferentialMotionModel`.

## N009

`nav2-bt-unknown-node` (nav2, warning)

A behavior-tree XML uses a node type that BehaviorTree.CPP, the distribution's Nav2 packages and the workspace do not provide (a typo, or a node of another release).

`bt_navigator` loads the tree at activation; an unknown node type fails with `Error at line …: Node not recognized`, the server does not activate and bringup aborts. Types from custom plugin libraries that rosfix cannot see are not reported.

## N010

`nav2-bt-unknown-subtree` (nav2, error)

`<SubTree ID>` refers to a behavior tree that no tree file defines, and is a near-miss of one that is defined (typo).

BehaviorTree.CPP resolves subtrees by ID when the tree is created; an unknown ID fails tree creation. IDs that resemble no tree in the workspace are not reported: bt_navigator also loads trees from installed search directories.

## A001

`launch-arg-undeclared` (launch, warning)

A launch configuration is used without a default, but no launch file that runs this one declares it.

`LaunchConfiguration('x')` / `$(var x)` fails with "launch configuration 'x' does not exist" unless `x` is declared (`DeclareLaunchArgument`, `<arg>`), passed by an including file, or given on the command line. Usually a typo of a declared argument.

## A002

`launch-arg-unused` (launch, info)

A launch argument is declared but never used in its file or the files it includes.

Setting it on the command line changes nothing. Either the option is dead or its use has a typo.

## A003

`launch-duplicate-node` (launch, warning)

Two nodes in one launch graph get the same fully qualified name.

ROS 2 does not enforce unique node names, but two nodes with one name share parameter services, overwrite each other's entries in `ros2 node list` and `ros2 param`, and receive each other's parameter-file sections. Give one of them another `name` or `namespace`.

## A005

`launch-unknown-container` (launch, error)

`LoadComposableNodes` targets a container that the launch file does not start.

`LoadComposableNodes(target_container=…)` waits for the container's load service. When the name matches none of the `ComposableNodeContainer`s the same file starts (often a namespace or name typo), loading waits forever and the components never run. Compared by the last name segment; files that start no container are not checked, since the container may come from elsewhere.

## A006

`launch-execute-process-spaces` (launch, error)

`ExecuteProcess(cmd=[...])` puts a whole command line into one element.

Without `shell=True`, every `cmd` element is one argument and the first is the program. `cmd=['ros2 run pkg exe']` therefore looks for a program literally named "ros2 run pkg exe" and fails with "file not found". Split the command (`['ros2', 'run', 'pkg', 'exe']`) or pass `shell=True`.

## A007

`launch-command-joined` (launch, error)

`Command([...])` joins its first part to the next without a space.

`Command` concatenates its parts as they are. `Command(['xacro', path])` runs `xacro/path/robot.urdf.xacro`, which does not exist, so the robot description is empty or launch fails. Write `'xacro '` with a trailing space, or put `' '` between the parts.

## A004

`launch-description-parsed-as-yaml` (launch, warning)

A robot description from `Command([... xacro ...])` is passed as a parameter without `ParameterValue(..., value_type=str)`, so launch parses it as YAML.

launch_ros reads every substitution result in a parameter dictionary with `yaml.safe_load`, including `ParameterValue(...)` without `value_type`. URDF text usually survives that as one long string, so the launch file works until the description gains a `: ` (an XML comment such as `<!-- note: ... -->` is enough). Then launch aborts with "Unable to parse the value of parameter robot_description as yaml", and robot_state_publisher, ros2_control and MoveIt do not start. `ParameterValue(Command([...]), value_type=str)` passes the text unchanged.

## D001

`net-domain-id-invalid` (network, error)

`ROS_DOMAIN_ID` is not an integer from 0 to 232.

The domain ID selects the DDS discovery ports; values that are not integers, or above 232, make participant creation fail. Use 0–101 or 215–232 on Linux.

## D002

`net-rmw-unknown` (network, error)

`RMW_IMPLEMENTATION` names no known middleware (likely a typo).

rcl loads the RMW library by this name; an unknown name aborts every node at startup.

## D003

`net-dds-config-missing` (network, error)

A middleware configuration file (`CYCLONEDDS_URI`, `FAST*_DEFAULT_PROFILES_FILE`, `ZENOH_*_CONFIG_URI`) does not exist or is not valid XML.

The middleware then fails to start or silently runs with defaults (other domain, transports or QoS than intended). rmw_zenoh_cpp stops initializing with "Invalid configuration file".

## D004

`net-localhost-only-deprecated` (network, info)

`ROS_LOCALHOST_ONLY` is deprecated since Jazzy.

Use `ROS_AUTOMATIC_DISCOVERY_RANGE=LOCALHOST` (and `ROS_STATIC_PEERS`); `ROS_LOCALHOST_ONLY` is ignored in newer releases.

## D005

`net-zenoh-value-invalid` (network, warning)

An rmw_zenoh_cpp environment variable has a value it cannot use.

`ZENOH_CONFIG_OVERRIDE` takes `key=value` pairs separated by `;`, each value in JSON5: `mode="peer"`, not `mode=peer`. A pair that is not JSON5 is ignored with a warning and one without `=` without any message. `ZENOH_ROUTER_CHECK_ATTEMPTS` that is not a number is read as 0, which waits for a router forever. Shared-memory sizes that are not positive numbers, or a message size threshold that is not a power of 2, are ignored.

## M001

`lifecycle-unmanaged-node` (lifecycle, warning)

A lifecycle node is launched next to a lifecycle manager that does not list it, so it is never configured or activated.

Lifecycle (managed) nodes start in the `unconfigured` state and publish nothing until a transition is requested. A `lifecycle_manager` only drives the nodes in its `node_names`. Add the node there (or give it its own `autostart`).

## M003

`lifecycle-publisher-not-activated` (lifecycle, error)

A lifecycle node overrides `on_activate` without activating its publishers, so they drop every message.

Since Humble, the base `rclcpp_lifecycle::LifecycleNode::on_activate` activates the node's LifecyclePublishers. An override that neither calls it nor `publisher->on_activate()` leaves them inactive: `publish()` logs "Trying to publish message on the topic ..., but the publisher is not activated" once and then drops messages silently. Nav2's own LifecycleNode wrapper is not checked.

## M002

`lifecycle-unknown-managed-node` (lifecycle, error)

A lifecycle manager's `node_names` lists a node that is not launched; bringup stops there.

The manager transitions nodes in order and waits for each one's lifecycle services. A misspelled or missing node blocks bringup of every node after it.

## F001

`tf-two-parents` (tf, error)

A frame gets two different parents in one launch graph (robot description and/or static transforms).

A tf frame has exactly one parent. With two publishers the tree flips between them or tf2 rejects one, and lookups through the frame fail or jump.

## F002

`tf-static-arguments` (tf, error)

A `static_transform_publisher` gets arguments it cannot parse, so it exits at startup.

Use the flag form `--x .. --yaw .. --frame-id <parent> --child-frame-id <child>` (or the deprecated positional form: 6 or 7 numbers, then parent and child).

## F003

`tf-leading-slash` (tf, error)

A frame used for tf lookups starts with `/`.

tf2 in ROS 2 strips a leading `/` from transforms it receives but rejects it in lookups (a ROS 1 convention), so every lookup with it fails. Only lookup frames are reported (e.g. `global_frame`, `odom_frame`); publisher-side ids such as a static broadcaster's `frame_id` work. Remove the slash.

## F004

`tf-unknown-frame` (tf, warning)

A frame parameter names no known frame but is close to one (likely a typo).

Known frames come from the robot description and static transforms. Lookups with a misspelled frame fail at runtime.

## F005

`tf-cycle` (tf, error)

The static transform tree contains a cycle (a frame is its own ancestor).

tf2 requires the frames to form a tree. A static transform or URDF joint that closes a loop, including one whose parent and child are the same frame, makes lookups across the loop fail.

## F007

`tf-listener-lifetime` (tf, error)

A tf2 TransformListener is created inside a callback, or kept only in a local variable that is destroyed.

A TransformListener fills its Buffer from `/tf` and `/tf_static` while it exists. Created inside a callback, it starts with an empty buffer on every call, so lookups fail with "frame does not exist". Kept only in a local of the constructor (C++), it is destroyed when the constructor returns and the buffer never receives transforms. Keep the Buffer and the listener as members, created once.

## F008

`tf-lookup-now-without-timeout` (tf, warning)

A transform is looked up at the current time without a timeout.

The newest transform in the buffer is always older than "now", so `lookupTransform(target, source, now())` fails with "Lookup would require extrapolation into the future" unless it may wait. Pass a timeout, look up the latest transform (`tf2::TimePointZero`, `rclpy.time.Time()`), or use the message's own stamp. Not reported when the function checks `canTransform` / `waitForTransform` first.

## F006

`tf-odom-published-twice` (tf, error)

robot_localization and a diff_drive_controller both broadcast the `odom` → `base_link` transform.

Both publish this transform by default: robot_localization's `publish_tf` (when `world_frame` is the odom frame) and diff_drive_controller's `enable_odom_tf`. tf2 then receives two sources for one transform, and the robot's pose jumps between the fused and the raw odometry in RViz and Nav2, without any error. When the filter fuses the wheel odometry, set `enable_odom_tf: false` on the controller.

## X001

`sros2-governance-weak` (security, warning)

The DDS-Security governance allows unauthenticated participants or disables protection.

Check allow_unauthenticated_participants, enable_join_access_control and the *_protection_kind settings.

## X002

`sros2-permissions-broad` (security, warning)

A permissions document grants access by default or through wildcards.

`<default>ALLOW</default>` or `*` in allow rules give the participant access to everything.

## X003

`sros2-permissions-expired` (security, error)

A permissions document's validity period has ended (or not yet started).

Participants with expired permissions are rejected by DDS-Security.

## X004

`sros2-enclave-unknown` (security, warning)

A launch file uses an enclave that no policy/keystore in the workspace defines.

The node will fail to start with security enforced.

## X005

`sros2-policy-graph-mismatch` (security, warning)

A node publishes or subscribes to a topic its security policy does not allow.

With enforcement on, the endpoint is denied at runtime.

## X006

`sros2-keystore-absolute-path` (security, info)

ROS_SECURITY_KEYSTORE is set to an absolute path in a launch file.

Absolute keystore paths do not work on other machines or containers.

## V001

`moveit-kinematics-unknown-group` (moveit, error)

A kinematics.yaml group is not a planning group of the SRDF, so its solver is never loaded.

MoveIt loads one kinematics solver per SRDF planning group, looked up by the group name. A block under any other name is valid YAML but ignored, and planning reports "No kinematics plugins defined" for the real group.

## V002

`moveit-joint-limits-unknown-joint` (moveit, warning)

A joint_limits.yaml entry names a joint the robot description does not have; its limits are never used.

MoveIt applies joint_limits.yaml entries by joint name on top of the URDF limits. An entry for a misspelled or renamed joint is ignored, so the planner keeps the URDF limits.

## V003

`moveit-joint-limit-integer` (moveit, error)

A joint limit in joint_limits.yaml is written as an integer, but MoveIt reads it as a double.

MoveIt reads max_position and min_position, and max_velocity, max_acceleration and max_jerk when the matching has_*_limits flag is true, as double parameters. `2` instead of `2.0` makes it log "expected [double] got [integer]" and skip that limit and the joint's limits read after it, so the planner keeps the URDF values. A limit whose flag is false is not read and not reported.

## V004

`moveit-srdf-unknown-name` (moveit, error)

The SRDF names a joint or link the robot description does not have.

Planning groups, chains, disabled collision pairs, end effectors and passive joints must use the URDF's names; MoveIt fails to build the robot model when one is missing.

## V006

`moveit-planning-plugin-scalar` (moveit, error)

On Jazzy and later, a planning pipeline file sets the old scalar `planning_plugin`.

Since Jazzy MoveIt reads the list `planning_plugins` (several planners per pipeline). A file written for Humble with `planning_plugin: ompl_interface/OMPLPlanner` leaves the list empty, and creating the pipeline throws "Planning plugin name is empty or not defined in namespace". The fix writes `planning_plugins: [ompl_interface/OMPLPlanner]`.

## V005

`moveit-controller-undefined` (moveit, warning)

moveit_controllers.yaml lists a controller that no ros2_control configuration in the workspace defines.

MoveIt's simple controller manager sends trajectories to the controllers it lists. A controller ros2_control does not run makes trajectory execution fail. Reported only when the workspace has ros2_control controller configuration.

## U001

`urdf-model-rejected` (urdf, error)

The robot description has an element urdfdom rejects, so the whole model fails to load.

urdfdom refuses a revolute or prismatic joint without `<limit>`, a `<limit>` without `effort` or `velocity`, and an `<inertial>` without `<mass value>` or with an `<inertia>` missing any of ixx, ixy, ixz, iyy, iyz, izz. robot_state_publisher, MoveIt and Gazebo then fail with "Failed to parse robot description"; the error names the joint or link only in the log.

## U002

`urdf-inertia-invalid` (urdf, warning)

A moving link's mass or inertia is not physically possible.

A mass of 0 or less, an inertia tensor that is not positive definite (all zeros, a zero or negative moment), or principal moments where one exceeds the sum of the other two cannot belong to a rigid body. Physics engines reject such a link or simulate it unstably: the robot jitters, sinks or flies away in Gazebo. Checked for links carried by revolute, continuous, prismatic, floating or planar joints; links on fixed joints are merged into their parent, so their values do not matter.

## U003

`urdf-mesh-missing` (urdf, error)

A `package://` mesh of a workspace package does not exist, or exists only with different letter case.

RViz and Gazebo look the mesh up by exact path. A missing file leaves the link without its visual or collision geometry ("Could not load resource"). A path that differs only in letter case works on Windows and macOS and fails on Linux. Not reported when a file of that name exists elsewhere in the package, since install rules can move it.

## U005

`urdf-gazebo-unknown-reference` (urdf, warning)

A `<gazebo reference="…">` element names no link or joint of the robot.

Gazebo applies `<gazebo reference>` settings (friction `mu1`/`mu2`, materials, sensors) to the link or joint of that name. A reference to a misspelled or renamed link matches nothing, and the settings are silently dropped: wheels without friction, cameras that never publish.

## U006

`urdf-simulator-plugin-unavailable` (urdf, error)

A simulator plugin in the robot description does not exist for Jazzy and later.

Jazzy and later releases ship only the new Gazebo (`gz-sim`); Gazebo Classic plugins (`libgazebo_ros_*.so`) are not released, and `ign_ros2_control-system` was renamed `gz_ros2_control-system`. Gazebo reports "Failed to load system plugin" and the robot has no drive, sensors or ros2_control. Classic plugins are reported only when the workspace spawns robots into the new Gazebo and launches no Gazebo Classic; test fixtures are skipped.

## U004

`urdf-joint-limit-range` (urdf, warning)

A revolute or prismatic joint's limit range is empty or zero.

When `<limit>` sets neither `lower` nor `upper`, urdfdom uses 0 for both and the joint cannot move: Gazebo holds it in place and planners report every target as out of bounds. A `lower` above `upper` leaves no valid position. For a revolute joint without bounds use type="continuous".

## O001

`ros1-launch-file` (ros1, warning)

A ROS 2 package contains a ROS 1 XML launch file.

ROS 1 launch files use `<node type=…>`, `<rosparam>` and `$(find pkg)`, which `ros2 launch` does not accept. A leftover file is either never used or fails when someone runs it. Port it (`exec=`, `<param from=…>`, `$(find-pkg-share pkg)`) or delete it; the ROS 2 migration guide lists every change.

## O002

`ros1-client-library` (ros1, warning)

A ROS 2 package contains Python or C++ written against the ROS 1 client libraries.

`rospy`, `roslib`, `rosbag`, `tf`, `actionlib`, `dynamic_reconfigure` and `ros/ros.h` do not exist in ROS 2: such a script fails with ModuleNotFoundError when run, and such a C++ file cannot compile. Files that also use rclpy or rclcpp, or guard the import with `except ImportError`, are not reported.

## O003

`ros1-catkin-package` (ros1, warning)

A catkin (ROS 1) package sits in a workspace of ROS 2 packages.

colcon builds a package that depends on catkin with the catkin build type, which fails where only ROS 2 is installed, and the failure stops `colcon build` for the whole workspace. Port the package to ament, or put an empty COLCON_IGNORE file in its directory so colcon skips it.

## I001

`interface-name-invalid` (interfaces, error)

A `.msg`/`.srv`/`.action` file, field or constant name does not follow rosidl's naming rules, so the package does not build.

rosidl requires CamelCase type names (`^[A-Z][A-Za-z0-9]*$`), lower-case field names with single underscores that do not end in one (`my_field`, not `myField`, `my__field` or `field_`), and upper-case constants (`MODE_A`). ROS 1 accepted `camelCase` fields, so ported messages often fail. rosidl stops at configure time with "is an invalid field name", after colcon has already built the package's dependencies. Renaming a field also changes the generated code, so programs that use it must be updated.

## I002

`interface-structure-invalid` (interfaces, error)

A `.msg`/`.srv`/`.action` file has a structure rosidl rejects.

A `.srv` needs exactly one line that is exactly `---` (no trailing spaces) and an `.action` exactly two. Every line needs a type and a name, a name may appear once per section, and constants must have a primitive type. A type written without its package must be an interface of the same package: ROS 1 resolved a bare `Header`, ROS 2 needs `std_msgs/Header`. rosidl stops the build of the package at configure time.

## H001

`localization-sensor-config` (localization, error)

A robot_localization sensor `*_config` list is not 15 booleans, uses nothing, or combines `_differential` with `_relative`.

Each `odomN_config`, `poseN_config`, `twistN_config` and `imuN_config` lists 15 flags by position: x, y, z, roll, pitch, yaw, their six velocities, then the three linear accelerations. robot_localization declares the list without checking its size, so a missing comma or entry shifts every later flag and the filter fuses the wrong variables, with no error. A list of only `false` subscribes to the sensor without using it. With both `_differential` and `_relative` true, robot_localization logs "Using differential mode" and ignores `_relative`.

## H002

`localization-default-base-frame` (localization, warning)

AMCL or slam_toolbox uses its default base frame `base_footprint`, which the robot description does not have.

AMCL's `base_frame_id` and slam_toolbox's `base_frame` default to `base_footprint`, while many robot descriptions only have `base_link` (the default of the costmaps, robot_localization and bt_navigator). The node then waits for a transform that never exists: "Timed out waiting for transform from base_footprint to map", and localization or mapping never starts. Reported only for a single fully evaluated robot description and launch graphs without static transform publishers.

## H003

`slam-start-pose` (localization, error)

slam_toolbox `map_start_pose` is not `[x, y, theta]`.

In localization mode slam_toolbox reads `map_start_pose` as exactly three numbers. Any other non-empty length makes it log "Incorrect number of arguments for map starting pose" and skip loading the serialized map. An empty list is valid and means "not set".

## K001

`api-shared-from-this-in-constructor` (api, error)

`shared_from_this()` is called in a constructor, which throws `std::bad_weak_ptr`.

`shared_from_this()` needs a `std::shared_ptr` that already owns the object, and `std::make_shared` creates it only after the constructor returns. Calling it in a node's constructor (often to build an `image_transport::ImageTransport`, a tf2 broadcaster or a helper object) throws `std::bad_weak_ptr`, and the node exits at startup. Calls inside lambdas in the constructor run later and are not reported.

## K002

`api-service-callback-no-return` (api, error)

An rclpy service callback never returns the response, so the client never gets a reply.

rclpy sends whatever the callback returns. A callback that fills in `response` but does not `return response` returns `None`, sending fails with a TypeError, and the caller waits forever (or times out).

## K003

`api-action-no-terminal-state` (api, warning)

An rclpy action execute callback never marks the goal as succeeded, aborted or canceled.

rclpy expects the execute callback to call `goal_handle.succeed()`, `abort()` or `canceled()`. Otherwise it logs "Goal state not set, assuming aborted" and the client receives ABORTED, even when the work succeeded. Callbacks that pass the goal handle on to another function are not reported.

## K004

`api-action-cancel-rejected` (api, warning)

An rclpy action server checks `is_cancel_requested`, but has no cancel callback, so cancel requests are always rejected.

`ActionServer`'s default `cancel_callback` returns `CancelResponse.REJECT`. The execute callback's cancel handling then never runs, and clients see their cancel request refused. Pass a `cancel_callback` that accepts.

## K005

`api-missing-qos` (api, error)

An rclpy publisher or subscription is created without a QoS argument, which raises TypeError at startup.

Unlike ROS 1's `queue_size` and rclcpp's overloads, rclpy's `create_publisher(msg_type, topic, qos_profile)` and `create_subscription(msg_type, topic, callback, qos_profile)` have no default for the QoS profile. Code ported from ROS 1 often leaves it out. Pass a depth (`10`) or a `QoSProfile`.

## K006

`api-timer-zero-period` (api, warning)

A timer is created with a period of 0, so it fires continuously.

rclcpp and rclpy accept a zero period and call the callback on every executor cycle, which keeps a CPU core busy and starves other callbacks on the same executor. Usually a unit mistake or a placeholder.

## G001

`gz-bridge-unsupported-pair` (gzbridge, error)

A ros_gz_bridge topic pairs a ROS type and a Gazebo type the bridge cannot convert between.

ros_gz_bridge looks up a converter by the exact ROS type string (`pkg/msg/Name`) and Gazebo type string (`gz.msgs.Name` or `ignition.msgs.Name`). A pair it has no converter for, or a type written in another form (`std_msgs/String`, `gz::msgs::Twist`), fails with "No template specialization for the pair" and that topic is not bridged. Pairs are checked against the ros_gz_bridge mapping table; types outside the table are not reported.

## G002

`gz-bridge-config-invalid` (gzbridge, error)

A ros_gz_bridge YAML entry is rejected when the bridge starts, so its topic is not bridged.

The bridge skips an entry that lacks `ros_type_name` or `gz_type_name`, sets `topic_name` together with `ros_topic_name` or `gz_topic_name`, or has a `direction` or `qos_profile` it does not know. Only an error line in the log shows it.

## G003

`gz-bridge-argument-invalid` (gzbridge, error)

A parameter_bridge argument does not follow `topic@ROS_TYPE@GZ_TYPE` (or `[` / `]` for one direction).

parameter_bridge parses its arguments before bridging anything. A malformed argument, for example a missing Gazebo type, makes it print its usage text and exit, so none of the topics in that launch action are bridged. An argument without a direction separator is bridged with the same text as both types, which fails.

## G004

`gz-bridge-unknown-key` (gzbridge, warning)

A ros_gz_bridge YAML entry has a key the bridge does not read.

The bridge reads a fixed set of keys and ignores the rest without a message. A misspelled key such as `ros_topic` or `direction_` is dropped, and the default (the other topic name, BIDIRECTIONAL) is used instead.

## G005

`gz-bridge-direction` (gzbridge, warning)

A one-way parameter_bridge topic points against how the ROS nodes use it.

`]` carries a topic from ROS to Gazebo only and `[` from Gazebo to ROS only. When the ROS nodes of the launch graph only subscribe to a `]` topic, they never get Gazebo's data (a sensor bridged the wrong way); when they only publish a `[` topic, Gazebo never gets their commands. Reported only when the endpoints of every other node in the launch graph are known.

## W001

`plugin-finding` (plugins, warning)

A finding reported by a WebAssembly rule plugin listed under [[plugins]] in rosfix.toml.

Plugins are rules written by you or a third party and compiled to WebAssembly (`wasm32-wasip1`). rosfix runs each one in a sandbox with no file, network or environment access, sends it the workspace files as JSON on stdin and reads its findings from stdout (see docs/PLUGINS.md). The message starts with `plugin/rule`. The plugin chooses the severity (or declares a default per rule); `rules = { id = "off" }` in the plugin's entry sets one plugin rule, while `rosfix: ignore[W001]` and `[rules] W001` apply to all plugin findings. A plugin may propose fixes: they are verified like rosfix's own and applied by `--fix --write` only when the entry sets `allow_fixes = true`; otherwise they are shown as suggestions.

## W002

`plugin-failed` (plugins, error)

A WebAssembly rule plugin did not run to completion, so its checks are missing from the report.

The plugin could not be loaded, was stopped by a sandbox limit (fuel, timeout, memory, imports it is not allowed), crashed, exited with a non-zero code, or printed output that is not valid plugin JSON. The finding points at the plugin's entry in rosfix.toml and names the cause. Raise `fuel`, `timeout_ms` or `memory_mb` there if the plugin needs more, or fix the plugin.

## W003

`plugin-log` (plugins, info, off by default)

A log line a WebAssembly rule plugin wrote while it ran (off by default).

Plugins can write debug lines (the SDK's `debug!` / `log`) to explain what they matched. They are hidden unless you turn this rule on: `[rules] W003 = "on"` in rosfix.toml. Each line becomes an info finding on the plugin's entry in rosfix.toml, prefixed with the plugin name.

## W004

`custom-rule` (custom, warning)

A finding from a rule written in rosfix.toml (`[[custom_rules]]`).

Teams can add simple rules to rosfix.toml without writing a plugin. Each `[[custom_rules]]` entry has an `id`, an optional `message`, `help` and `severity` (default warning), and exactly one check:
- `pattern`: a regular expression over the text of the files of `kinds` (default: all); matches that also match an `allow` expression are skipped. `{match}` in the message is the matched text. `replace` adds a fix (`$1` inserts a group); `autofix = true` lets `fix --write` apply it after verification.
- `node_requires_param`: every launched node sets this parameter (`{node}`, `{param}`).
- `node_forbids_param`: no launched node sets this parameter, or sets it to `value` when given (`{node}`, `{param}`, `{value}`).
- `topic_name`: every topic a launched node publishes or subscribes to matches this regular expression (`{topic}`, `{node}`).
- `node_name`: every explicitly named node matches this regular expression (`{node}`).
- `package_requires`: every workspace package declares a dependency on this package (`{package}`, `{param}`).
- `package_requires_file`: every workspace package contains this file (`{package}`, `{param}`).
- `launch_requires_arg`: every launch file run as a root declares this launch argument (`{param}`).
- `topic_qos`: endpoints on topics matching this regular expression use `reliability` and/or `durability` (`{topic}`, `{node}`, `{value}`).
- `param_range`: numeric parameters whose name matches this regular expression lie within `min` and/or `max` (`{param}`, `{value}`, `{node}`).

`paths` (globs), `packages` and `executables` narrow where a rule applies. Unknown values are not reported. The message starts with the rule's id. `# rosfix: ignore[W004]` hides one finding; remove the entry to drop the rule.
