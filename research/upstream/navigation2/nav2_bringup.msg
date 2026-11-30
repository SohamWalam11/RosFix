nav2_bringup: declare missing dependencies in package.xml

- `rviz2` is used by a launch file in package `nav2_bringup` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `robot_state_publisher` is used by a launch file in package `nav2_bringup` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
