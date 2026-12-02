# Field review of L014-L017 (2026-12-01)

Scan: `research/s9_build_rules/scan.py` over the 830 cached Jazzy repositories of the field
study (research/.cache/head), packaging agent only, release build of the v033 branch.
`scan.jsonl` holds the 19 findings of the final build; every one was read by hand.

| rule | first scan | final | verdict |
|---|---:|---:|---|
| L014 no `ament_package()` | 125 in 15 repos | 3 in 3 repos | 3 real: test or example packages that are never registered (`adi_imu_test`, `moveit_ros_tests`, the KUKA SDK examples) |
| L015 test-only dependency required outside `if(BUILD_TESTING)` | 5 | 5 | 5 real declaration mistakes (`nav_msgs`, `rcutils`, `rcpputils`, `rmw_implementation_cmake`, `ament_cmake_gtest`); all still satisfied through other dependencies, so the rule is info |
| L016 no build tool declared | 69 in 21 repos | 9 in 6 repos | 9 real omissions (`ign_rviz` x3, `socketcan_adapter` x2, `wireless_watcher`, `jig_example`, `rmf_fleet_adapter_python`, `zenoh_security_tools`); all still satisfied through other dependencies, so the rule is info |
| L017 ament_python package not indexed | 2 | 2 | 2 real: `tf_static_relay` and `carla_common` install no `data_files`, so `ros2 run` cannot find them |

False positives removed during the review, and what removed them:

- L014, 122: the CMake reader stopped at an escaped quote in an unquoted argument
  (`-DROOT_DIR=\"${...}/\"`) and lost the rest of the file, a reader bug that also hid
  executables and installs from the other packaging checks (fixed); catkin (ROS 1) packages,
  which default to ament_cmake without an explicit build type (now skipped; O003 reports
  them); wrappers `autoware_ament_auto_package()` and `jig_auto_package()` (accepted); and
  slam_toolbox's `lib/karto_sdk`, built by its parent's `add_subdirectory` (skipped).
- L016, 60: `<depend>`/`<build_depend>` on `ament_cmake`, and build tools that bring it
  (`autoware_cmake`, `rosidl_default_generators`), now count.
