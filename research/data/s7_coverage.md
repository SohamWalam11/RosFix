# rosfix coverage of the ISSTA 2024 misconfiguration taxonomy

128 rules; 128 of them are mapped below. 52 sub-categories of the taxonomy, as Study 1's labelling guide lists them (research/s1_mined/LABELING.md; it splits Timeliness into simulation time and other timing assumptions): 22 covered, 14 partial, 1 gap, 15 not static.

Study 1 has 278 hand-labelled genuine fixes. By the verdict of their sub-category: 266 covered, 7 partial, 3 gap, 2 not static, 0 under labels outside this table.

A covered sub-category means rules detect its usual file-level form, not that every instance is found: Study 1 measures recall on real fixes separately.

| category | sub-category | verdict | rules | Study 1 fixes | not detected |
|---|---|---|---|---:|---|
| Messages | Format | partial | T003 G001 I001 I002 | 0 | type disagreements between endpoints and invalid interface files; not wrong field contents |
| Messages | No Publisher | covered | T005 T001 | 0 |  |
| Messages | Conflicting Publishers | gap |  | 0 | two publishers on a topic that expects one (F006 covers the TF case) |
| Messages | Filters | not static |  | 0 |  |
| Messages | Periodic | partial | K006 | 0 | only a zero-period timer |
| Messages | Frequency | partial | C010 | 0 | only controller update rates |
| Messages | Stale Data | not static |  | 0 |  |
| Messages | Synchronization | covered | Q001 Q002 Q003 Q004 Q005 Q006 | 0 | QoS incompatibilities |
| Launch | Includes | covered | L005 A001 R001 | 4 |  |
| Launch | Duplication | covered | A003 | 0 |  |
| Launch | Race Conditions | partial | M001 M002 A005 | 0 | lifecycle bring-up and container targets; not general start-up order |
| Launch | Arguments | covered | A001 A002 A004 A006 A007 | 10 |  |
| Launch | Environment variables | covered | D001 D002 D003 D004 D005 X006 | 0 |  |
| Parameters | Missing | covered | P005 P009 | 5 |  |
| Parameters | Default | partial | P005 | 1 | a missing default; not a default that is wrong for the robot |
| Parameters | Dead Writes | covered | P001 P002 P003 P007 Q005 G004 V001 V002 | 11 |  |
| Parameters | Incorrect | covered | P004 P006 C009 V003 H001 H003 N004 | 2 | types, declared ranges and validators; not values that are valid but wrong |
| Parameters | Dependency | partial | P008 N005 C004 | 0 | known contradictions only |
| Semantic Types | Constraints | partial | P006 C009 | 0 | declared constraints only |
| Semantic Types | Color Format | not static |  | 0 |  |
| Semantic Types | Pointcloud Transformations | not static |  | 0 |  |
| Semantic Types | Image Transformations | not static |  | 0 |  |
| Semantic Types | Physical Units | partial | U002 U004 | 0 | physically impossible inertia and empty joint limits |
| Names | Mismatches | covered | T001 T002 T005 T006 F004 N003 C001 C005 V004 H002 | 4 |  |
| Names | Namespaces | covered | T004 F003 | 1 |  |
| Names | Remapping | covered | T002 | 2 |  |
| Nodes | Missing | covered | L001 M002 A005 | 0 |  |
| Nodes | Incorrect | covered | L001 L003 L006 L010 C003 N002 N008 N009 U006 | 7 | wrong executable, plugin or component names |
| Nodes | Nodelet manager | covered | A005 L006 L010 | 0 | ROS 2 component containers |
| Timeliness | Simulation time | covered | S001 S002 S003 S004 S005 | 3 |  |
| Timeliness | Timing assumptions | partial | E001 E002 E004 F008 | 0 | executor deadlocks and blocking callbacks; not timing between machines |
| TF | Incorrect Transform | partial | F002 F003 F005 | 0 | malformed or cyclic static transforms; not wrong offsets |
| TF | Missing Transform | partial | F004 N003 H002 | 0 | frames named in parameters; transforms broadcast at runtime need a broadcaster catalog |
| TF | Duplication of transforms | covered | F001 F006 | 0 |  |
| Embedded DSL | Navigation Stack | covered | N001 N002 N003 N004 N005 N006 N008 N009 N010 N011 | 0 |  |
| Embedded DSL | URDF | covered | U001 U002 U003 U004 U005 U006 | 5 |  |
| Embedded DSL | MoveIt! | covered | V001 V002 V003 V004 V005 V006 | 1 |  |
| Embedded DSL | ROS Control | covered | C001 C002 C003 C004 C005 C006 C007 C008 C009 C010 C011 C012 C013 | 2 |  |
| Embedded DSL | Robot Localization | covered | H001 F006 | 0 |  |
| Calibration | Cameras | partial | L013 | 0 | only a camera_info_url that cannot be loaded |
| Calibration | Odometry | not static |  | 0 |  |
| Calibration | PID controller parameters | not static |  | 0 |  |
| Contextual | Simulation vs. Real | not static |  | 0 |  |
| Contextual | Application-Environment | not static |  | 0 |  |
| Contextual | Actuators | not static |  | 0 |  |
| Contextual | Sensors | not static |  | 0 |  |
| Contextual | Mechanical | not static |  | 0 |  |
| Contextual | Compute | not static |  | 0 |  |
| Other Challenges | Documentation | not static |  | 0 |  |
| Other Challenges | BUG:Component | partial | K001 K002 K003 K004 K005 E003 F007 M003 P010 | 0 | known API misuse in node code |
| Other Challenges | BUG:Infrastructure | not static |  | 2 |  |
| Other Challenges | Simulation | partial | G001 G002 G003 G004 G005 U005 U006 | 0 | ros_gz_bridge and simulator plugins |
| Launch | Syntax | partial | R001 | 1 | a file that does not parse; not wrong code that parses |
| Launch | Malformed XML | covered | R001 | 1 |  |
| Launch | Merge conflict markers | covered | R001 | 1 | the file does not parse |
| Launch | File path | covered | L005 L011 | 1 |  |
| Packaging | Dependency | covered | L002 L009 | 170 |  |
| Packaging | Install | covered | L003 L004 L010 L011 | 36 |  |
| Packaging | Entry point | covered | L003 L012 | 0 |  |
| Packaging | Build sources | partial | L007 L011 | 3 | interface and install sources; not CMake source lists |
| Packaging | Build config | partial | L008 | 2 | interface packages only |
| Packaging | ROS 1 leftovers | covered | O001 O002 O003 | 0 |  |
| Packaging | Build condition | gap |  | 1 | planned: CMake and package.xml checks (0.3.3) |
| Packaging | Build flags | gap |  | 1 | planned: CMake and package.xml checks (0.3.3) |
| Packaging | CMake API | gap |  | 1 | planned: CMake and package.xml checks (0.3.3) |
| Security | SROS2 | covered | X001 X002 X003 X004 X005 X006 | 0 | not in the taxonomy |
