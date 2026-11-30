nav2_map_server: declare missing dependencies in package.xml

- `rclcpp_components` is found with find_package()/ament_target_dependencies() in package `nav2_map_server` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_lifecycle_manager` is used by a launch file in package `nav2_map_server` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_common` is imported by a launch file in package `nav2_map_server` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
