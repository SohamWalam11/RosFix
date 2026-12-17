# Announcement drafts

Not posted anywhere yet. Check every number against the current release before posting.

## ROS Discourse (category: Projects)

**Title:** rosfix: a static checker for ROS 2 configuration errors that span files

Hi all,

A ROS 2 system is configured across launch files, parameter YAML, C++ and Python nodes,
package.xml and robot descriptions. Each file can be valid on its own while the combination is
wrong: a parameter set in YAML that the node never declares, so the value is silently dropped; a
launch file that starts an executable that does not exist; a YAML key that no longer matches the
node's namespace; a publisher and subscriber whose QoS can never connect.

rosfix reads all of these files together and reports the combinations that break. Some examples it
found in public Jazzy repositories (all confirmed by hand):

- a launch file including `gazebo.launch.py` from a package that has no such file;
- parameter keys for `ptu_driver` while the node is launched as `/ptu/ptu_driver`, so all nine
  values are ignored;
- a node section without `ros__parameters:`, so none of its values apply.

What it is:

- 135 rules in 21 agents (parameters, topics, QoS, launch, ros2_control, Nav2, MoveIt, SROS 2, ...);
- on 12 open-source repositories, all 96 findings we reviewed were correct;
- fixes are offered only when re-analysis shows they remove the finding;
- knowledge packs for Humble, Jazzy and Kilted, so installed packages are understood without
  their source;
- runs offline; one binary, no ROS installation needed (but it reads the sourced workspace if there
  is one).

Try it:

    pip install rosfix
    rosfix src/

CI: a GitHub Action (`SohamWalam11/RosFix@v0.2.10`), a pre-commit hook, and SARIF output for code
scanning. Repository and docs: https://github.com/SohamWalam11/RosFix

We are three students at Dwarkadas J. Sanghvi College of Engineering, Mumbai. False positives are
the thing we most want to hear about: please open an issue with the file and the finding.

## Weekly Robotics / ROS News (two sentences)

rosfix is a static checker for ROS 2 that reads launch files, parameter YAML, node source and
package manifests together, catching configuration errors that only appear when the files are
combined (undeclared parameters, missing executables, namespace mismatches, incompatible QoS). It
ships as a pip package, a GitHub Action and a pre-commit hook: https://github.com/SohamWalam11/RosFix

## ROSCon lightning talk (abstract, about 100 words)

**Valid files, broken robot: finding cross-file configuration errors in ROS 2.**
Most ROS 2 configuration errors are not in any single file: the YAML is valid, the launch file
runs, the node compiles, and still the parameter is silently ignored. rosfix is an open-source
static analyzer that resolves the launch graph, applies the same parameter rules as rcl, and checks
every file against every other. We show five real bugs it found in public Jazzy repositories, how
it reaches full precision on the findings we reviewed, and how to add it to CI in one line.
