# Study 2 re-run: 826 repositories compared

Skipped: 0 (Counter())
Findings: 4426 before, 4438 after; 2 disappeared, 14 new.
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
| L002 | 1133 | 1133 | 0 | 0 |
| L003 | 28 | 28 | 0 | 0 |
| L004 | 62 | 62 | 0 | 0 |
| L005 | 23 | 23 | 0 | 0 |
| L006 | 4 | 4 | 0 | 0 |
| L007 | 34 | 34 | 0 | 0 |
| L008 | 8 | 8 | 0 | 0 |
| L009 | 292 | 292 | 0 | 0 |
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
| P003 | 951 | 963 | 0 | 12 |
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

- P003 autowarefoundation/autoware_core `localization/autoware_core_localization/launch/autoware_core_localization.launch.xml:43`: `type` is not declared by node `/localization/twist_estimator/twist_estimator_relay` (class `relay` in <rosfix knowledge pack: jazzy>/topic_
- P003 autowarefoundation/autoware_core `localization/autoware_core_localization/launch/autoware_core_localization.launch.xml:44`: `reliability` is not declared by node `/localization/twist_estimator/twist_estimator_relay` (class `relay` in <rosfix knowledge pack: jazzy>
- P003 fkie/fkie-multi-agent-suite `fkie_mas_daemon/tests/launch/test_composable_launch.py:84`: `autostart` is not declared by node `/my_container` (class `component_container_isolated` in <rosfix knowledge pack: jazzy>/rclcpp_component
- P003 introlab/rtabmap_ros `rtabmap_examples/launch/euroc_datasets.launch.py:120`: `world_frame` is not declared by node `/ComplementaryFilterROS` (class `complementary_filter_node` in <rosfix knowledge pack: jazzy>/imu_com
- P003 introlab/rtabmap_ros `rtabmap_examples/launch/realsense_d435i_combined.launch.py:54`: `depth_module.emitter_enabled` is not declared by node `imu_filter_madgwick/imu_filter_madgwick_node` (class `imu_filter_madgwick_node` in <
- S002 ADVRHumanoids/nicla_vision_ros2 `launch/nicla_sim.launch.py:174`: a simulator is launched, but node `/ros_gz_image` does not set `use_sim_time`, so it runs on wall-clock time
- S002 open-rmf/rmf_demos `rmf_demos_gz/launch/include/airport_terminal/airport_terminal_caddy.launch.xml:8`: a simulator is launched, but node `/teleop_twist_keyboard` does not set `use_sim_time`, so it runs on wall-clock time
