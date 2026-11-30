moveit_ros_trajectory_cache: declare missing dependencies in package.xml

- `moveit_ros_warehouse` is found with find_package()/ament_target_dependencies() in package `moveit_ros_trajectory_cache` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `tf2` is found with find_package()/ament_target_dependencies() in package `moveit_ros_trajectory_cache` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
