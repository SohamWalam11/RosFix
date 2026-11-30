moveit_ros_visualization: declare missing dependencies in package.xml

- `moveit_ros_planning` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `moveit_msgs` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `moveit_core` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `octomap_msgs` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `rclcpp_action` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `rviz_common` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `rviz_default_plugins` is found with find_package()/ament_target_dependencies() in package `moveit_ros_visualization` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
