# rosfix 0.3.3 plan

Status: planned, not started. Release date not set.

0.3.3 covers the gaps found in the December 2026 review of recent research, of the ROS 2
releases since Jazzy, and of other ROS tools. It builds on 0.3.0–0.3.2 and keeps every rule
and command of earlier versions.

Rule IDs below are provisional. P011, T007, T008 and L018–L020 are already taken by work in
progress, so they are not reused. Every new rule must:

- fire only on what the files show, and stay silent when a fact is unresolved;
- come with a positive and a negative test fixture;
- be run on the 830-repository field corpus, with every finding reviewed by hand before
  release, like L014–L017;
- have an automatic fix only when the fix is mechanical and passes the usual verification.

## 1. Lyrical Luth (ROS 2 LTS, May 2026)

rosfix has no data for Lyrical, so the per-distribution rules (P007, C012/C013, N008, V006)
do not fire for it.

Work:

- Build the Lyrical knowledge pack (and refresh Rolling) from the released sources, with the
  `rosdep` keys.
- Add `lyrical` to `--distro`, `distro =` in rosfix.toml and `migrate --to`.
- Each rename below becomes a P007/C012-style finding with a verified fix where the mapping
  is one-to-one. Semantic changes get a "behaviour changed" note instead of a fix.

| Proposed | Change | Example | Fails |
|---|---|---|---|
| C014 | Remaps on `ros2_control_node` no longer reach controllers (ros2_control #3016) | `Node(executable='ros2_control_node', remappings=[('/diffbot_base_controller/cmd_vel', '/cmd_vel')])` | silently; the remap belongs on the spawner (`--controller-ros-args "--remap ..."`) |
| C015 | `goal_time: 0.0` in joint_trajectory_controller now aborts at once (default 10 s); `action_execution_timeout` removed | `constraints: {goal_time: 0.0}` | silently |
| C016 | joint_state_broadcaster no longer publishes `/dynamic_joint_states` (`publish_dynamic_joint_states` removed) | a subscriber to `/dynamic_joint_states` with JSB as its only source | silently |
| C017 | tricycle_controller replaced by tricycle_steering_controller; `cmd_vel_timeout` (ms) became `reference_timeout` (s) | `cmd_vel_timeout: 500` | silently, wrong unit |
| N012 | Nav2 behavior-server parameters moved under each plugin | top-level `max_rotational_vel` instead of `spin.max_rotational_vel`; also `simulate_ahead_time`, `projection_time`, `cmd_vel_teleop` | silently; defaults apply |
| N013 | Nav2 Kilted removals | costmap `map_topic` (now under `static_layer`), `dock_backwards` (now `dock_direction: backward`), `error_code_names` (now `error_code_name_prefixes`) | silently, except `error_code_names` (startup) |
| C018 | robot_state_publisher `use_robot_description_topic: true` with no other `robot_description` publisher | RSP, controller manager and RViz all wait | silently |
| P012 | Ranges on array parameters are enforced (rclcpp #2828) | an array value outside its declared range that Kilted accepted | at startup |

Also from the same review, lower priority: pid_controller `enable_feedforward` (Kilted),
diff_drive `has_*_limits` (Kilted) and `publish_rate` (Lyrical), GripperActionController
plugins (Kilted), MoveIt Jazzy `request_adapters`/`response_adapters` split (extends V006).

## 2. Launch semantics

One model of launch ordering and scope (`SetParameter`, `SetRemap`, `PushROSNamespace`,
`GroupAction`, and the arguments each included file declares) covers this whole group. It
also feeds `why`, which can then show scoped parameters and remaps.

| Proposed | Problem | Example | Fails |
|---|---|---|---|
| A008 | An include passes an argument the included file never declares (A001 covers the opposite) | `IncludeLaunchDescription(..., launch_arguments={'use_namespace': 'True'})` after Nav2 removed it | silently ignored |
| A009 | `SetParameter` / `SetRemap` placed after the actions it should affect | `SetParameter(name='use_sim_time', value=True)` written after the nodes | silently |
| A010 | Unknown attribute or element in launch XML/YAML | `namesapce="..."`, `type=` instead of `exec=` | at launch, or silently for some attributes |
| M004 | Lifecycle nodes with no lifecycle manager anywhere in the graph (M001 fires only when one exists) | Nav2's `navigation_launch.py` launched alone after the single-manager change | silently; servers stay unconfigured |

## 3. Executors and callbacks

Sources: Chen & Chen, "An Empirical Study of Interaction Bugs in ROS-based Software"
(arXiv 2507.10235, 2025; 121 bugs in ROS 2 Humble projects); Kate et al., ROSCallBaX
(FSE 2025).

| Proposed | Problem | Example | Fails |
|---|---|---|---|
| E005 | A node is created but never added to an executor or spun; or added twice | `auto n2 = std::make_shared<X>();` and only `n1` spun | silently / exception |
| E006 | Callback group setup that has no effect | Reentrant group on a SingleThreadedExecutor; rclpy group created but never passed to `create_*`; MultiThreadedExecutor with every callback in the default group | silently, no concurrency |
| E007 | Executor created or nodes added and removed inside a loop | a new executor for every `spin_until_future_complete` call | high CPU, no error |
| E008 | Events executor with `use_sim_time` (timers ignore `/clock`, rclcpp #2480); blocking calls in rclpy `AsyncNode` callbacks | `EventsExecutor` and `use_sim_time: true`; `time.sleep` in an `async def` callback | silently |

E008's first half needs checking against the current executor before it ships: the issue may
be fixed in Lyrical's `EventsCBGExecutor`.

## 4. Topics and QoS

| Proposed | Problem | Example | Fails |
|---|---|---|---|
| T009 | Twist vs TwistStamped on `cmd_vel`, per distribution | Jazzy diff_drive takes TwistStamped while Nav2 publishes Twist; Kilted Nav2 publishes TwistStamped (`enable_stamped_cmd_vel`) to a base or `ros_gz_bridge` entry still on Twist | silently |
| (T007) | Several publishers on one command topic | Nav2 and teleop both on `/cmd_vel` without twist_mux | silently; finish the rule already in progress |
| Q007 | Contradictions inside one QoS profile (from QoS Guard, arXiv 2509.03381) | BEST_EFFORT with TRANSIENT_LOCAL; KEEP_LAST depth above `max_samples_per_instance`; lifespan shorter than the deadline period | silently |
| Q008 | DDS XML partition or ownership mismatch between writer and reader | writer `<partition>` names the reader lacks; EXCLUSIVE ownership on one side only | silently |
| T010 | message_filters synchronizer whose inputs cannot line up | subscribers with different QoS, or one input on sim time and one on wall time | silently; the callback never fires |

## 5. Units and frames

Sources: Canelas et al., "Is it a Bug? Understanding Physical Unit Mismatches in Robot
Software" (ICRA 2024); Kate et al., PhysFrame (FSE 2021).

| Proposed | Problem | Example | Fails |
|---|---|---|---|
| U007 | Degrees where radians are expected (P011 covers YAML values only) | URDF `<origin rpy="0 0 90"/>`; `static_transform_publisher --yaw 90` | silently |
| F009 | Quaternion that is not normalised | `--qx 0 --qy 0 --qz 1 --qw 1` | warning or rejected transform (verify per distribution) |
| K007 | Timer period in the wrong unit | rclpy `create_timer(100, cb)` meant as 100 ms; `std::chrono::seconds(rate)` where `rate` is in Hz | silently |
| F010 | Hard-coded frame name in multi-robot launches | `"base_link"` in code while the launch namespaces several robots without a frame prefix | silently, frames collide |
| F011 | Stamped message published with `header.frame_id` never set | a `PointCloud2` filled and published without a frame | silently dropped by RViz, tf2 and message filters |

## 6. Middleware and security

| Proposed | Problem | Example | Fails |
|---|---|---|---|
| D006 | `rmw_zenoh_cpp` with no `rmw_zenohd` router | `RMW_IMPLEMENTATION=rmw_zenoh_cpp` and no router in the launch graph or compose files | silently; peers never meet |
| D007 | Fast DDS profile variable not read by this distribution | `FASTDDS_DEFAULT_PROFILES_FILE` on Humble/Jazzy (ignored); `FASTRTPS_DEFAULT_PROFILES_FILE` from Kilted (deprecated) | silently; the XML is not loaded |
| X007 | Security enabled without enforcement | `ROS_SECURITY_ENABLE=true` without `ROS_SECURITY_STRATEGY=Enforce` | silently falls back to no security |
| X008 | Signed permissions out of date | `permissions.xml` changed after `permissions.p7s` was signed | the old policy applies |

## 7. Packaging and CI

| Proposed | Problem | Example | Fails |
|---|---|---|---|
| L021 | Tests that never run | `tests_require=['pytest']` without `extras_require={'test': [...]}`: colcon finds zero tests and CI passes | silently |
| L022 | Dash keys in setup.cfg | `script-dir`, `install-scripts` | build error on setuptools 78+ |
| L023 | `ament_target_dependencies()` | deprecated in Kilted; suggest `target_link_libraries(x PUBLIC rclcpp::rclcpp)` | build warning, later error |
| L024 | Declared dependency unused, or of the wrong kind | `exec_depend` on a package whose headers appear in public headers (needs `build_export_depend`) | build or downstream failure |

## 8. New configuration domains

A new agent, `config` (prefix J), for files that have no rules yet:

| Proposed | Problem |
|---|---|
| J001 | twist_mux: an input topic nobody publishes, a lock topic nobody publishes, two inputs with the same priority |
| J002 | diagnostic_aggregator: an analyzer whose `path`, `contains` or `startswith` matches no diagnostic source in the workspace |
| J003 | Image encoding mismatch between a publisher's declared encoding and a consumer's expected one (`bgr8` vs `rgb8`) |

## 9. Larger features

1. **`migrate --to lyrical`** with verified fixes for every one-to-one rename in section 1.
   Highest priority, because Lyrical is the current LTS.
2. **`colcon test` integration.** An `ament_cmake` hook (like `lint_launch_ament_cmake`) and
   JUnit/xUnit output, so findings appear in `colcon test-result` and on the build farm.
3. **Launch ordering and scope model** (section 2), shared by the A-rules, `why` and `graph`.
4. **Static-to-runtime bridge.** Export the expected graph and topic rates for
   rosgraph_monitor and greenwave_monitor; extend `drift` to compare with the live
   `/rosgraph` topic.
5. **Autoware `*.schema.json`** as a parameter constraint source next to
   `declare_parameter` and generate_parameter_library.
6. **MCP.** Every other ROS MCP server works on a live robot; the closest static one
   (ros2-workspace-mcp) has seven tools, no rule catalogue and no fixes. Keep the verified
   static tools as the core and add read-only live-graph and rosbag tools.

## 10. Learning from fixes

rosfix should remember what each user decides and get better from it, without sending code
anywhere and without making more wrong edits.

**Level 1: memory on the user's machine.** Stored in rosfix's cache next to `history.jsonl`.

- Accepted fixes: a mistake fixed once (`max_lin_vel` to `max_linear_velocity`) gets the
  same answer next time.
- Rejected fixes: a fix that was reverted, or a finding silenced with `# rosfix: ignore`,
  is not offered again.
- Workspace vocabulary: names the workspace already uses rank higher.
- Trusted fixes (`learn.rs`, `fix --write --trusted`): already written, not yet committed
  to any branch. It goes in first.

**Level 2: the ranker adapts on the user's machine.** The built-in ranker is small enough
to retrain on the user's accepted and rejected fixes in milliseconds. The adapted model is
used only if it makes no more wrong picks than the shipped one on a test set built into the
binary (the release gate, run locally). `rosfix model reset` returns to the shipped model.

**Level 3: opt-in community learning.** Users who opt in send only numbers: the rule ID,
the 16 string features of each option and which option was chosen. No names, paths or code.
They go to the existing telemetry Worker and D1. A monthly batch job (local or GitHub
Actions) retrains, runs the release gate, and ships a model that passes in the next release
or as a checksum-verified download from Hugging Face. Each install's contribution is
capped, a pattern must come from many installs, and the gate always applies, so a few bad
submissions cannot steer the model.

**Level 4: learning from public code.** A weekly GitHub Actions job mines public ROS 2
repositories for commits that replaced a wrong name with the right one, adds them to the
training data, retrains and runs the gate.

Tier models read text, so they learn only from public code (level 4), never from users.
Order: level 1, level 2, level 4, then level 3 once there are enough users. No paid cloud
service is needed: Cloudflare's free tier, GitHub Actions and Hugging Face cover it.

## 11. Fix ranker: better inputs, same size

Measured on the built-in ranker's 3,005 held-out cases (5 folds):

| Mistake | Cases | Correct | Abstained | Wrong |
|---|---:|---:|---:|---:|
| typo, plural, camelCase | 716 | 661 | 55 | 0 |
| swapped words, abbreviation | 434 | 357 | 74 | 3 |
| double typo | 265 | 159 | 106 | 0 |
| abbreviation + typo | 256 | 97 | 148 | 11 |
| dropped word | 132 | 24 | 107 | 1 |
| right answer absent, sibling names offered | 925 | | 893 abstained | 32 |
| right answer absent, unrelated names offered | 277 | | 276 abstained | 1 |

32 of the 48 wrong picks are sibling names (`max_vel_x` for `max_vel_y`), which no string
model can separate. Dropped words are the weakest kind (24 of 132), and 62% of real one-name
fixes in the field-study history drop a word. A larger model does not fix either: the
32-unit hidden layer was right more often (6,694 vs 6,438) but made more wrong picks (53 vs
50), and nano gained 7 correct picks with 2 more wrong ones. Both failed the gate.

So the model stays the same size and gets better inputs:

1. **Dropped-word features:** every typed word appears in the option in order; the option
   only adds a common ROS word (`_node`, `_server`, `_controller`) or a namespace.
2. **ROS abbreviation dictionary** mined from the 1,462-repository corpus (`vel` to
   `velocity`, `freq` to `frequency`, `tol` to `tolerance`).
3. **Context features against siblings:** the option is already set in the same YAML block;
   the value's type matches the option's declared type; the value is near the option's
   default or within its declared range.
4. **Per-rule calibration:** each rule gets its own abstain threshold.

Target: fewer abstentions on dropped words and abbreviations, fewer wrong picks on sibling
names, and no more wrong picks than now in any fold. A larger model is tried again only when
the training data has grown by an order of magnitude (for example from level 3), and ships
only if it passes the same gate.

## 12. Evaluation

Run before release, results into README.md and the paper:

- Chen & Chen's 121 Humble interaction bugs (recall on sections 3 and 4).
- RoboBugBench: 33 Nav2 defects (arXiv 2610.16369).
- Robo-SWE, the ROS 2 subset (huggingface.co/datasets/vharatian/Robo-SWE).
- The ROSCallBaX artifact (doi 10.5281/zenodo.13882807), ROS 2 subjects only.
- QoS Guard's 41 rules as the specification for Q007/Q008.
- The 830-repository field corpus, every new finding reviewed by hand.

## Open questions

- Some sources were read as abstracts only: ROSCallBaX's exact checks and the SROS2 details
  behind X008 need confirming before those rules are written.
- E008 (events executor and sim time) may already be fixed upstream.
- F009: whether tf2 rejects or only warns on a non-normalised quaternion differs by
  distribution.
- Whether the Lyrical YAML type tags (`!!str`) change parsing on older distributions.
