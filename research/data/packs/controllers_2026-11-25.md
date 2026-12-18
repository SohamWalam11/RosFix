# Controller parameters the packs do not carry

26 ros2_controllers packages with generate_parameter_library specs, 356 declared parameter names (Jazzy).

Corpus: 154 controller sections of upstream controllers in 22 repositories; 623 keys checked; 57 keys not declared by the controller (0 with a close declared name).

Sections per controller: `joint_state_broadcaster` 68, `joint_trajectory_controller` 41, `forward_command_controller` 30, `diff_drive_controller` 5, `imu_sensor_broadcaster` 3, `force_torque_sensor_broadcaster` 3, `pose_broadcaster` 3, `mecanum_drive_controller` 1

13 distinct (controller, key) pairs; 33 keys exist only in the Humble spec (removed or renamed since).

| controller | key | occurrences | repositories | note |
|---|---|---:|---:|---|
| `joint_trajectory_controller` | `state_publish_rate` | 28 | 10 | Humble only |
| `joint_trajectory_controller` | `interface_name` | 5 | 2 |  |
| `diff_drive_controller` | `use_stamped_vel` | 4 | 3 | Humble only |
| `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.trajectory` | 3 | 1 |  |
| `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.goal` | 3 | 1 |  |
| `force_torque_sensor_broadcaster` | `state_interface_names` | 3 | 2 |  |
| `force_torque_sensor_broadcaster` | `topic_name` | 3 | 2 |  |
| `joint_trajectory_controller` | `start_position_control` | 2 | 1 |  |
| `joint_trajectory_controller` | `hold_position_on_startup` | 2 | 1 |  |
| `diff_drive_controller` | `preserve_turning_radius` | 1 | 1 |  |
| `diff_drive_controller` | `publish_cmd` | 1 | 1 |  |
| `diff_drive_controller` | `publish_wheel_data` | 1 | 1 |  |
| `diff_drive_controller` | `wheels_per_side` | 1 | 1 | Humble only |

## All occurrences

| repository | file | controller | key | closest declared | note |
|---|---|---|---|---|---|
| EliteRobots/Elite_Robots_CS_ROS2_Driver | `elite_robots_driver\config\elite_cs_controllers.yaml` | `force_torque_sensor_broadcaster` | `state_interface_names` |  |  |
| EliteRobots/Elite_Robots_CS_ROS2_Driver | `elite_robots_driver\config\elite_cs_controllers.yaml` | `force_torque_sensor_broadcaster` | `topic_name` |  |  |
| EliteRobots/Elite_Robots_CS_ROS2_Driver | `elite_robots_driver\config\elite_cs_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| EliteRobots/Elite_Robots_CS_ROS2_Driver | `elite_robots_driver\config\elite_cs_controllers_5f.yaml` | `force_torque_sensor_broadcaster` | `state_interface_names` |  |  |
| EliteRobots/Elite_Robots_CS_ROS2_Driver | `elite_robots_driver\config\elite_cs_controllers_5f.yaml` | `force_torque_sensor_broadcaster` | `topic_name` |  |  |
| EliteRobots/Elite_Robots_CS_ROS2_Driver | `elite_robots_driver\config\elite_cs_controllers_5f.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| Kinovarobotics/ros2_kortex | `kortex_description\arms\gen3\6dof\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| Kinovarobotics/ros2_kortex | `kortex_description\arms\gen3\7dof\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| Kinovarobotics/ros2_kortex | `kortex_description\arms\gen3_lite\6dof\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| Kinovarobotics/ros2_kortex | `kortex_moveit_config\kinova_gen3_6dof_robotiq_2f_85_moveit_config\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| Kinovarobotics/ros2_kortex | `kortex_moveit_config\kinova_gen3_7dof_robotiq_2f_85_moveit_config\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| Kinovarobotics/ros2_kortex | `kortex_moveit_config\kinova_gen3_lite_moveit_config\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\gazebo_controller_manager.yaml` | `joint_trajectory_controller` | `interface_name` |  |  |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\gazebo_controller_manager.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\hardware_controller_manager.yaml` | `diff_drive_controller` | `preserve_turning_radius` |  |  |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\hardware_controller_manager.yaml` | `diff_drive_controller` | `publish_cmd` |  |  |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\hardware_controller_manager.yaml` | `diff_drive_controller` | `publish_wheel_data` |  |  |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\hardware_controller_manager.yaml` | `diff_drive_controller` | `use_stamped_vel` |  | Humble only |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\hardware_controller_manager.yaml` | `joint_trajectory_controller` | `interface_name` |  |  |
| ROBOTIS-GIT/turtlebot3_manipulation | `turtlebot3_manipulation_bringup\config\hardware_controller_manager.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| UniversalRobots/Universal_Robots_ROS2_Driver | `ur_robot_driver\config\ur_controllers.yaml` | `force_torque_sensor_broadcaster` | `state_interface_names` |  |  |
| UniversalRobots/Universal_Robots_ROS2_Driver | `ur_robot_driver\config\ur_controllers.yaml` | `force_torque_sensor_broadcaster` | `topic_name` |  |  |
| UniversalRobots/Universal_Robots_ROS2_Driver | `ur_robot_driver\config\ur_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| UniversalRobots/Universal_Robots_ROS2_GZ_Simulation | `ur_simulation_gz\config\ur_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| UniversalRobots/Universal_Robots_ROS2_GZ_Simulation | `ur_simulation_gz\doc\resources\ur_controllers_test.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_5dof.yaml` | `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.goal` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_5dof.yaml` | `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.trajectory` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_5dof.yaml` | `joint_trajectory_controller` | `interface_name` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_5dof.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_7dof.yaml` | `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.goal` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_7dof.yaml` | `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.trajectory` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_7dof.yaml` | `joint_trajectory_controller` | `interface_name` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\controllers_7dof.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.goal` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `constraints.joint_trajectory_controller.joint1.trajectory` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `hold_position_on_startup` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `hold_position_on_startup` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `start_position_control` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `start_position_control` |  |  |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\hardware_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| brukg/SO-100-arm | `so_arm_100_moveit_config\config\ros2_controllers.yaml` | `joint_trajectory_controller` | `interface_name` |  |  |
| clearpathrobotics/clearpath_common | `clearpath_manipulators_description\config\arm\kinova_gen3_6dof\control.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| clearpathrobotics/clearpath_common | `clearpath_manipulators_description\config\arm\kinova_gen3_7dof\control.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| clearpathrobotics/clearpath_common | `clearpath_manipulators_description\config\arm\kinova_gen3_lite\control.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| clearpathrobotics/clearpath_common | `clearpath_manipulators_description\config\arm\universal_robots\control.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| clearpathrobotics/clearpath_common | `clearpath_manipulators_description\config\lift\ewellix\control_jtc.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| clearpathrobotics/ewellix_lift_common | `ewellix_description\config\control\jtc.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| cyberbotics/webots_ros2 | `webots_ros2_husarion\resource\rosbot_controllers.yaml` | `diff_drive_controller` | `use_stamped_vel` |  | Humble only |
| cyberbotics/webots_ros2 | `webots_ros2_husarion\resource\rosbot_xl_controllers.yaml` | `diff_drive_controller` | `use_stamped_vel` |  | Humble only |
| kuka-ros/kuka_robot_descriptions | `kuka_resources\config\fake_hardware_config_6_axis.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| kuka-ros/kuka_robot_descriptions | `kuka_resources\config\fake_hardware_config_6_axis_kl.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| kuka-ros/kuka_robot_descriptions | `kuka_resources\config\fake_hardware_config_7_axis.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| ros-industrial/ros2_canopen | `canopen_tests\config\cia402_multichannel_system\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| ros-industrial/ros2_canopen | `canopen_tests\config\cia402_system\ros2_controllers.yaml` | `joint_trajectory_controller` | `state_publish_rate` |  | Humble only |
| rt-net/raspimouse_sim | `raspimouse_gazebo\config\raspimouse_controllers.yaml` | `diff_drive_controller` | `use_stamped_vel` |  | Humble only |
| rt-net/raspimouse_sim | `raspimouse_gazebo\config\raspimouse_controllers.yaml` | `diff_drive_controller` | `wheels_per_side` |  | Humble only |
