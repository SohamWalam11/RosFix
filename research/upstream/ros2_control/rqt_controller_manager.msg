rqt_controller_manager: declare missing dependencies in package.xml

- `ament_index_python` is imported by Python code in package `rqt_controller_manager` but not declared in its package.xml
  A package uses another ROS package that is not declared in package.xml.

Each change was checked by analysing the workspace again: the problem is gone and no new one appears.
Found with rosfix (https://github.com/SohamWalam11/ros2-safety-lint), rules L002.
