# copied from ament_cmake_rosfix/ament_cmake_rosfix-extras.cmake

find_package(ament_cmake_test QUIET REQUIRED)

include("${ament_cmake_rosfix_DIR}/ament_rosfix.cmake")

ament_register_extension("ament_lint_auto" "ament_cmake_rosfix"
  "ament_cmake_rosfix_lint_hook.cmake")
