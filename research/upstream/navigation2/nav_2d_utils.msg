nav_2d_utils: declare missing dependencies in package.xml

- `nav2_ros_common` is found with find_package()/ament_target_dependencies() in package `nav_2d_utils` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `rclcpp_lifecycle` is found with find_package()/ament_target_dependencies() in package `nav_2d_utils` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
