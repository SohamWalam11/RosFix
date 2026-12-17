# Integrations with the ROS 2 ecosystem

Everything here is ready to submit but has not been submitted. Each item needs the maintainers'
review in the target project.

| Directory | What | Where it goes |
|---|---|---|
| `rosdistro/` | rosdep key `python3-rosfix-pip` (pip install of `rosfix`) | PR to [ros/rosdistro](https://github.com/ros/rosdistro), file `rosdep/python.yaml` |
| `ament_rosfix/` | ament linter: runs rosfix, prints findings, writes xUnit for `colcon test-result` | this repository; ROS Index lists it once the repository has a `doc:` entry in rosdistro |
| `ament_cmake_rosfix/` | CMake API: `ament_rosfix()` and an `ament_lint_auto` hook | same |
| `industrial_ci/` | `ROSFIX=true\|pedantic` and `ROSFIX_ARGS` options (ROS 2 only) | PR to [ros-industrial/industrial_ci](https://github.com/ros-industrial/industrial_ci) |

## Order

1. **rosdep key.** Apply `rosdistro/0001-rosdep-add-python3-rosfix-pip.patch` to a fork of
   ros/rosdistro and open a PR that links https://pypi.org/project/rosfix/. The ament packages
   depend on this key.
2. **ament packages.** After the key is merged, add a `doc:` entry for this repository to
   `humble`, `jazzy`, `kilted` and `rolling` `distribution.yaml` (type git, branch `main`) so ROS
   Index lists `ament_rosfix` and `ament_cmake_rosfix`. A binary release through bloom is not
   possible while rosfix comes from pip: the build farm does not install pip keys.
3. **industrial_ci.** Apply `industrial_ci/0001-add-ROSFIX-option.patch` (made against
   industrial_ci 125164b) and open a PR.

## Using the linter in a package

ament_cmake package (`package.xml`: `<test_depend>ament_lint_auto</test_depend>` and
`<test_depend>ament_cmake_rosfix</test_depend>`):

    if(BUILD_TESTING)
      find_package(ament_lint_auto REQUIRED)
      ament_lint_auto_find_test_dependencies()
    endif()

or call it directly with `find_package(ament_cmake_rosfix REQUIRED)` and
`ament_rosfix(FAIL_ON warning)`. ament_python package (`<test_depend>ament_rosfix</test_depend>`),
in `test/test_rosfix.py`:

    import pytest
    from ament_rosfix.main import main

    @pytest.mark.linter
    def test_rosfix():
        assert main(argv=['.']) == 0, 'rosfix found errors'

## Status of testing

- `ament_rosfix`: 5 unit tests (`python -m pytest integrations/ament_rosfix/test`), and a run
  against the rosfix binary on `site/examples/params` (3 errors, valid xUnit).
- `ament_cmake_rosfix`: follows `ament_cmake_flake8`; not yet built in a ROS workspace.
- `industrial_ci` patch: `bash -n` passes; not yet run in a CI job.
