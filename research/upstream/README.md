# Upstream patches (prepared, not submitted)

Verified fixes from `rosfix fix --patch-dir`, one patch and commit message per ROS package, for
the 12 evaluation repositories (shallow clones in
`crates/ros2-safety-mutate/tests/fixtures/real_world_datasets`, Jazzy knowledge pack):

    rosfix fix <repo> --no-ros --distro jazzy --patch-dir research/upstream/<repo>

| repository | package patches | fixes |
|---|---:|---:|
| navigation2 | 12 | 40 |
| moveit2 | 16 | 31 |
| demos | 7 | 8 |
| turtlebot3 | 3 | 8 |
| rmf_ros2 | 2 | 2 |
| ros2_control | 1 | 1 |
| **total** | **41** | **90** |

Every patch passes `git apply --check` against its clone. All 90 fixes declare a missing
dependency in `package.xml` (rule L002). The other repositories had no automatically fixable
findings.

## Before submitting

Nothing here has been sent anywhere. For each patch:

1. Check that the repository's default branch still has the problem (the clones are shallow
   and may be behind).
2. Read the dependency: is it really needed at runtime (`exec_depend`) or only for tests
   (`test_depend`)? rosfix adds `<depend>` or `<exec_depend>` from where the package is used.
3. Read the contribution guidelines; some projects want an issue first or a DCO sign-off.
4. Apply and commit: `git apply PKG.patch && git commit -s -F PKG.msg`.

## Outcomes

Record each pull request here. Merged, closed and changed counts give a precision measure that
does not depend on our own review (Section V of the paper).

| repository | package | PR | status | maintainer response |
|---|---|---|---|---|
| | | | not submitted | |
