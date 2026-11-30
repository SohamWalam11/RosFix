nav2_simple_commander: declare missing dependencies in package.xml

- `launch_ros` is imported by a launch file in package `nav2_simple_commander` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `ros_gz_sim` is used by a launch file in package `nav2_simple_commander` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_minimal_tb4_sim` is used by a launch file in package `nav2_simple_commander` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `robot_state_publisher` is used by a launch file in package `nav2_simple_commander` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `nav2_bringup` is used by a launch file in package `nav2_simple_commander` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
