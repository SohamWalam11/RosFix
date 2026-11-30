moveit_py: declare missing dependencies in package.xml

- `control_msgs` is imported by Python code in package `moveit_py` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.
- `moveit` is imported by Python code in package `moveit_py` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
