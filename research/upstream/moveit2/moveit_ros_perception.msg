moveit_ros_perception: declare missing dependencies in package.xml

- `geometry_msgs` is found with find_package()/ament_target_dependencies() in package `moveit_ros_perception` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `visualization_msgs` is found with find_package()/ament_target_dependencies() in package `moveit_ros_perception` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
