# 0.3.2 packs: corpus re-run against 0.3.1

Re-run of Study 2's 826 cached rosdistro Jazzy repositories (same commits) with the released
rosfix 0.3.1 Windows binary (SHA-256 checked against SHA256SUMS) and with 0.3.2: knowledge packs
from 58 upstream repositories (0.3.1: 9; the first 0.3.2 batch: 36), free-function parameter
declarations opening the package's nodes in the packs, and `$ROS_PYTHON_VERSION` conditions in
package.xml. Command: `research/s2_field/rerun.py run` for each binary, then `diff`.

Findings: 4,424 with 0.3.1 and 4,424 with 0.3.2. No hand-checked true positive disappeared.

## Hand check of every changed finding

| Change | Count | Verdict |
|---|---:|---|
| P003 on foxglove_bridge (`port`, `address`, `tls`, ...) | 0 | Before the fix 25 false positives: foxglove_bridge declares every parameter in `declareParameters(rclcpp::Node*)` through constants (`PARAM_PORT`). Such declarations now open the package's nodes in the pack. |
| L009 on `$ROS_PYTHON_VERSION == 2` dependencies | -16 | False positives in 0.3.1: `python-setuptools`, `python-rospkg`, `python-yaml`, ... only apply to Python 2 (ROS 1). Now counted as ROS 1 dependencies. |
| P003 `repeat_rate`, `key_timeout` on teleop_twist_keyboard (LeoRover) | +2 | Real: ROS 1 parameters, the ROS 2 node declares `speed`, `turn`, `stamped`, `frame_id`. |
| P003 `type`, `reliability` on topic_tools `relay` (autoware_core) | +2 | Real: relay does not declare them. |
| P003 `dev` on joy_node (create3_examples) | +1 | Real: ROS 1 name; ROS 2 joy reads `device_id` or `device_name`. |
| P003 `world_frame` on the complementary filter (rtabmap_ros) | +1 | Real: the node reads `fixed_frame`. |
| P003 `publish_tf` on apriltag_ros (2 nodes) | +2 | Real: christianrauch/apriltag_ros does not declare it (ROS 1 apriltag_ros did). |
| P003 `show_gui` on mvsim (mrpt_navigation) | +1 | Real: a ROS 1 dynamic_reconfigure parameter; the ROS 2 node reads `headless`. |
| P003 `depth_module.emitter_enabled` on imu_filter_madgwick (rtabmap_ros) | +4 | Intentional: one parameter set shared by the camera and the filter. |
| P003 `autostart` on component_container_isolated (navigation2, fkie test) | +2 | Harmless: the container ignores it; Nav2 bringup passes it on purpose. |
| S002 node label | 2 changed | Same finding; the node is now named by the pack's default name. |
| L002 `ament_index_python` (rqt_robot_monitor) | +1 | Not a 0.3.2 change: 0.3.1 reports it too; the 0.3.1 run of this repository returned no findings once. |


Skipped: 0 (Counter())
Findings: 4424 before, 4424 after; 18 disappeared, 18 new.
Triaged findings that disappeared: {}; triaged findings still reported: {'tp': 57, 'fp': 112, 'unsure': 3, 'tp_intentional': 21}.

| Rule | Before | After | Gone | New |
|---|---:|---:|---:|---:|
| A001 | 17 | 17 | 0 | 0 |
| A002 | 49 | 49 | 0 | 0 |
| A003 | 3 | 3 | 0 | 0 |
| A004 | 61 | 61 | 0 | 0 |
| C001 | 4 | 4 | 0 | 0 |
| C002 | 16 | 16 | 0 | 0 |
| C004 | 12 | 12 | 0 | 0 |
| C005 | 75 | 75 | 0 | 0 |
| C008 | 1 | 1 | 0 | 0 |
| C012 | 17 | 17 | 0 | 0 |
| C013 | 6 | 6 | 0 | 0 |
| E001 | 9 | 9 | 0 | 0 |
| E002 | 56 | 56 | 0 | 0 |
| E003 | 2 | 2 | 0 | 0 |
| F002 | 2 | 2 | 0 | 0 |
| F008 | 3 | 3 | 0 | 0 |
| G002 | 1 | 1 | 0 | 0 |
| K002 | 2 | 2 | 0 | 0 |
| K003 | 2 | 2 | 0 | 0 |
| K004 | 2 | 2 | 0 | 0 |
| K005 | 4 | 4 | 0 | 0 |
| L001 | 130 | 130 | 0 | 0 |
| L002 | 1132 | 1133 | 0 | 1 |
| L003 | 28 | 28 | 0 | 0 |
| L004 | 62 | 62 | 0 | 0 |
| L005 | 23 | 23 | 0 | 0 |
| L006 | 4 | 4 | 0 | 0 |
| L007 | 34 | 34 | 0 | 0 |
| L008 | 8 | 8 | 0 | 0 |
| L009 | 291 | 275 | 16 | 0 |
| L012 | 1 | 1 | 0 | 0 |
| L014 | 2 | 2 | 0 | 0 |
| L015 | 5 | 5 | 0 | 0 |
| L016 | 9 | 9 | 0 | 0 |
| L017 | 2 | 2 | 0 | 0 |
| M001 | 1 | 1 | 0 | 0 |
| M003 | 9 | 9 | 0 | 0 |
| N001 | 1 | 1 | 0 | 0 |
| N003 | 3 | 3 | 0 | 0 |
| N005 | 4 | 4 | 0 | 0 |
| N006 | 1 | 1 | 0 | 0 |
| N008 | 82 | 82 | 0 | 0 |
| N009 | 2 | 2 | 0 | 0 |
| O001 | 55 | 55 | 0 | 0 |
| O002 | 96 | 96 | 0 | 0 |
| P001 | 11 | 11 | 0 | 0 |
| P002 | 215 | 215 | 0 | 0 |
| P003 | 951 | 966 | 0 | 15 |
| P004 | 32 | 32 | 0 | 0 |
| P005 | 121 | 121 | 0 | 0 |
| P007 | 3 | 3 | 0 | 0 |
| Q004 | 16 | 16 | 0 | 0 |
| Q005 | 2 | 2 | 0 | 0 |
| R001 | 24 | 24 | 0 | 0 |
| S001 | 8 | 8 | 0 | 0 |
| S002 | 51 | 51 | 2 | 2 |
| S005 | 1 | 1 | 0 | 0 |
| T001 | 20 | 20 | 0 | 0 |
| T002 | 11 | 11 | 0 | 0 |
| T003 | 20 | 20 | 0 | 0 |
| T004 | 30 | 30 | 0 | 0 |
| U002 | 53 | 53 | 0 | 0 |
| U004 | 12 | 12 | 0 | 0 |
| U005 | 3 | 3 | 0 | 0 |
| X001 | 487 | 487 | 0 | 0 |
| X002 | 19 | 19 | 0 | 0 |
| X003 | 5 | 5 | 0 | 0 |

## Disappeared findings with a triage verdict


## New findings (up to 5 per rule)

- L002 ros-visualization/rqt_robot_monitor `src/rqt_robot_monitor/robot_monitor.py:37`: `ament_index_python` is imported by Python code in package `rqt_robot_monitor` but not declared in its package.xml
- P003 autowarefoundation/autoware_core `localization/autoware_core_localization/launch/autoware_core_localization.launch.xml:43`: `type` is not declared by node `/localization/twist_estimator/twist_estimator_relay` (class `relay` in <rosfix knowledge pack: jazzy>/topic_
- P003 autowarefoundation/autoware_core `localization/autoware_core_localization/launch/autoware_core_localization.launch.xml:44`: `reliability` is not declared by node `/localization/twist_estimator/twist_estimator_relay` (class `relay` in <rosfix knowledge pack: jazzy>
- P003 fkie/fkie-multi-agent-suite `fkie_mas_daemon/tests/launch/test_composable_launch.py:84`: `autostart` is not declared by node `/my_container` (class `component_container_isolated` in <rosfix knowledge pack: jazzy>/rclcpp_component
- P003 introlab/rtabmap_ros `rtabmap_examples/launch/realsense_d435i_combined.launch.py:54`: `depth_module.emitter_enabled` is not declared by node `imu_filter_madgwick/imu_filter_madgwick_node` (class `imu_filter_madgwick_node` in <
- P003 introlab/rtabmap_ros `rtabmap_examples/launch/realsense_d435i_stereo.launch.py:54`: `depth_module.emitter_enabled` is not declared by node `imu_filter_madgwick/imu_filter_madgwick_node` (class `imu_filter_madgwick_node` in <
- S002 ADVRHumanoids/nicla_vision_ros2 `launch/nicla_sim.launch.py:174`: a simulator is launched, but node `/ros_gz_image` does not set `use_sim_time`, so it runs on wall-clock time
- S002 open-rmf/rmf_demos `rmf_demos_gz/launch/include/airport_terminal/airport_terminal_caddy.launch.xml:8`: a simulator is launched, but node `/teleop_twist_keyboard` does not set `use_sim_time`, so it runs on wall-clock time
