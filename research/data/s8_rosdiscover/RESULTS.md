# ROSDiscover's detection benchmark, ported to ROS 2 (2026-12-01)

Script: `research/s8_rosdiscover/port.py`. Dataset: rosqual/rosdiscover-evaluation at
4648ad9 (2024-06-10), `experiments/detection/subjects`. Tool: rosfix 0.2.10 (the 128-rule
build), `rosfix check --no-ros --format json`.

ROSDiscover's 30 detection subjects are ROS 1 systems (AutoRally, Autoware, Husky, MAVROS,
TurtleBot). rosfix reads ROS 2 only, so each subject's recovered run-time architecture
(nodes, publishers, subscriptions, services, clients, by resolved name and type) is
written out as a ROS 2 workspace for the buggy and the fixed version, and rosfix is run on
both. Ground truth for a subject is the set of names whose endpoints the fix changed. A
subject counts as detected when a buggy-version finding names one of them and the fixed
version has no finding with the same rule and message.

## Summary

| | subjects |
|---|---:|
| in the benchmark | 30 |
| portable (both architectures recovered) | 14 |
| portable, and the fix changes an endpoint (ground truth not empty) | 8 |
| ROSDiscover detected (its own error-report.csv), all subjects | 6 |
| ROSDiscover detected, portable subjects | 6 |
| rosfix detected, default rules | 0 |
| rosfix detected, T005 on (closed world) | 5 |

All five rosfix detections are T005: a subscription with no publisher anywhere in the
launch graph. T005 is off by default, because a workspace is rarely the whole system;
ROSDiscover assumes it is. With the default rules no finding separates buggy from fixed.

## Per subject (T005 on)

| subject | ground-truth names | ROSDiscover | rosfix | why rosfix misses it |
|---|---:|---|---|---|
| autorally-01 | 4 | detected | detected (T005) | |
| autorally-02 | 0 | no report | - | fix changes no endpoint |
| autorally-03 | 20 | detected | missed | the recovered fixed architecture still has the unpublished `/left_camera` and `/right_camera` subscriptions, so the finding is in both versions |
| autorally-04 | 0 | not detected | - | fix changes no endpoint |
| autorally-08 | 0 | no report | - | fix changes no endpoint |
| autoware-01 | 14 | detected | missed | the subscriber's node has an endpoint whose name was not recovered (`\unknown`); rosfix then does not treat the graph as closed and reports no T005 |
| autoware-02 | 10 | no report | detected (T005) | |
| autoware-03 | 0 | no report | - | fix changes no endpoint |
| autoware-07 | 5 | no report | detected (T005) | |
| autoware-11 | 2 | detected | missed | `/clicked_point` is an RViz tool topic, which rosfix treats as published from outside the workspace by design |
| husky-02 | 10 | detected | detected (T005) | |
| husky-04 | 10 | detected | detected (T005) | |
| husky-06 | 0 | not detected | - | fix changes no endpoint |
| turtlebot-01 | 0 | not detected | - | fix changes no endpoint |

"No report" means the subject has no ROSDiscover error report in the repository.

## Limits

- The port keeps names, types and connections. It loses what the ROS 1 launch files,
  parameters and nodelet loading did beyond that, so rules about launch files, parameters
  and packaging are not exercised.
- 16 of 30 subjects have no recovered architecture for one or both versions and could not
  be ported.
- ROBUST (221 bugs) has no ROS 2 bug: none of its bug files mentions rclcpp, rclpy or
  ROS 2. Its recall is therefore not measured here; a measurement would need each bug
  reproduced in ROS 2 by hand.
