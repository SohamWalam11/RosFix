# Run by ament_lint_auto: check the package directory with the default threshold, or with
# ament_cmake_rosfix_FAIL_ON (error, warning or info) when the package sets it.

if(DEFINED ament_cmake_rosfix_FAIL_ON)
  ament_rosfix(FAIL_ON "${ament_cmake_rosfix_FAIL_ON}")
else()
  ament_rosfix()
endif()
