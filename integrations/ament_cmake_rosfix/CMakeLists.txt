cmake_minimum_required(VERSION 3.8)

project(ament_cmake_rosfix NONE)

find_package(ament_cmake_core REQUIRED)
find_package(ament_cmake_export_dependencies REQUIRED)

ament_export_dependencies(ament_cmake_test ament_rosfix)

ament_package(
  CONFIG_EXTRAS "ament_cmake_rosfix-extras.cmake"
)

install(
  DIRECTORY cmake
  DESTINATION share/${PROJECT_NAME}
)
