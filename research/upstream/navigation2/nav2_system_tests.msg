nav2_system_tests: declare missing dependencies in package.xml

- `angles` is found with find_package()/ament_target_dependencies() in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `behaviortree_cpp` is found with find_package()/ament_target_dependencies() in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `pluginlib` is found with find_package()/ament_target_dependencies() in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `action_msgs` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_behaviors` is used by a launch file in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_costmap_2d` is used by a launch file in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `lifecycle_msgs` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `sensor_msgs` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_controller` is used by a launch file in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_smoother` is used by a launch file in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `robot_localization` is used by a launch file in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `geographic_msgs` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `rcl_interfaces` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_simple_commander` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `std_srvs` is imported by Python code in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `ros_gz_sim` is used by a launch file in package `nav2_system_tests` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
