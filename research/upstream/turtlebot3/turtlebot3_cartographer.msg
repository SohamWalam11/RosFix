turtlebot3_cartographer: declare missing dependencies in package.xml

- `launch_ros` is imported by a launch file in package `turtlebot3_cartographer` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `rviz2` is used by a launch file in package `turtlebot3_cartographer` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
