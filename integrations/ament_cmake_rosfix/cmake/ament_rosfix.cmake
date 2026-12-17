#
# Add a test that checks the package with rosfix.
#
# rosfix analyses launch, parameter, C++/Python node, manifest and robot description files
# together, so the default is the whole package directory.
#
# :param TESTNAME: the name of the test, default: "rosfix"
# :type TESTNAME: string
# :param FAIL_ON: the lowest severity that fails the test (error, warning or info),
#   default: "error"
# :type FAIL_ON: string
# :param ARGN: the files or directories to check, default: the package directory
# :type ARGN: list of strings
#
# @public
#
function(ament_rosfix)
  cmake_parse_arguments(ARG "" "TESTNAME;FAIL_ON" "" ${ARGN})
  if(NOT ARG_TESTNAME)
    set(ARG_TESTNAME "rosfix")
  endif()
  if(NOT ARG_FAIL_ON)
    set(ARG_FAIL_ON "error")
  endif()

  find_program(ament_rosfix_BIN NAMES "ament_rosfix")
  if(NOT ament_rosfix_BIN)
    message(FATAL_ERROR "ament_rosfix() could not find program 'ament_rosfix'")
  endif()

  set(result_file "${AMENT_TEST_RESULTS_DIR}/${PROJECT_NAME}/${ARG_TESTNAME}.xunit.xml")
  set(cmd "${ament_rosfix_BIN}" "--xunit-file" "${result_file}" "--fail-on" "${ARG_FAIL_ON}")
  list(APPEND cmd ${ARG_UNPARSED_ARGUMENTS})

  file(MAKE_DIRECTORY "${CMAKE_BINARY_DIR}/ament_rosfix")
  ament_add_test(
    "${ARG_TESTNAME}"
    COMMAND ${cmd}
    OUTPUT_FILE "${CMAKE_BINARY_DIR}/ament_rosfix/${ARG_TESTNAME}.txt"
    RESULT_FILE "${result_file}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
  )
  set_tests_properties(
    "${ARG_TESTNAME}"
    PROPERTIES
    LABELS "rosfix;linter"
  )
endfunction()
