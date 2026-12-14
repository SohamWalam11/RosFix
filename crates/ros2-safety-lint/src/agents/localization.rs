//! Localization agent: robot_localization and slam_toolbox configuration.
//!
//! - H001 a robot_localization sensor `<topic>N_config` list that is not 15 booleans
//!   (x, y, z, roll, pitch, yaw, their velocities, then linear accelerations). The node
//!   declares it without a size check, so a missing comma or entry shifts every later
//!   field, and the filter fuses the wrong variables. Also reported: a list with every entry
//!   false (the sensor is subscribed but never used), and `_differential` together with
//!   `_relative` on one sensor (robot_localization then ignores `_relative`).
//!
//! - H002 AMCL or slam_toolbox on its default base frame `base_footprint`, which the robot
//!   description does not have.
//! - H003 slam_toolbox `map_start_pose` that is not `[x, y, theta]`.
//!
//! Sensor lists are read from parameter files directly, whatever node loads them: these
//! names are specific to robot_localization.

use super::{Agent, Context};
use crate::diag::Diagnostic;
use crate::facts::ParamValue;
use crate::source::FileId;
use crate::workspace::FileKind;

pub struct LocalizationAgent;

const SENSORS: &[&str] = &["odom", "pose", "twist", "imu"];

/// `odom0_config` → Some("odom0") when the key is a robot_localization sensor list.
fn sensor_key(name: &str) -> Option<&str> {
    let base = name.strip_suffix("_config")?;
    SENSORS
        .iter()
        .any(|s| {
            base.strip_prefix(s)
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        .then_some(base)
}

/// Nodes whose base frame defaults to `base_footprint`: (parameter, default).
fn default_base(n: &crate::resolve::NodeInstance) -> Option<(&'static str, &'static str)> {
    match (n.pkg.as_deref(), n.exec.as_deref()) {
        (Some("nav2_amcl"), Some("amcl")) => Some(("base_frame_id", "base_footprint")),
        (Some("slam_toolbox"), _) => Some(("base_frame", "base_footprint")),
        _ => None,
    }
}

/// H002: AMCL or slam_toolbox left at its default base frame `base_footprint` while the only
/// robot description has no such link (and nothing in the launch graph publishes a static
/// transform that could add it). The node then waits for a transform that never exists:
/// "Timed out waiting for transform from base_footprint to map".
fn default_base_frames(cx: &Context, out: &mut Vec<Diagnostic>) {
    let [robot] = cx.ix.robots.as_slice() else {
        return;
    };
    if robot.partial {
        return;
    }
    let mut seen = std::collections::BTreeSet::new();
    for root in &cx.graph.roots {
        if root.partial
            || root
                .nodes
                .iter()
                .any(|n| n.exec.as_deref() == Some("static_transform_publisher"))
        {
            continue;
        }
        for n in root.nodes.iter().filter(|n| n.param_sources_complete) {
            let Some((param, default)) = default_base(n) else {
                continue;
            };
            if n.param(param).is_some()
                || robot.links.iter().any(|l| l == default)
                || !seen.insert(n.decl.loc)
            {
                continue;
            }
            let has = robot
                .links
                .iter()
                .find(|l| l.as_str() == "base_link")
                .cloned();
            let mut d = Diagnostic::new(
                "H002",
                n.decl.loc,
                format!(
                    "`{}` uses the default `{param}: {default}`, but the robot description has no `{default}` link, so it waits for a transform that never exists (\"Timed out waiting for transform from {default}\")",
                    n.display_name()
                ),
            );
            if let Some(b) = has {
                d = d.help(format!("Set `{param}: {b}` (the base frame the rest of the stack uses), or add a `{default}` link to the URDF."));
            }
            out.push(d);
        }
    }
}

/// H003: slam_toolbox `map_start_pose` must be `[x, y, theta]`.
fn slam_start_pose(cx: &Context, out: &mut Vec<Diagnostic>) {
    for (f, pf) in &cx.ix.param_files {
        if cx.ix.external_files.contains(f) {
            continue;
        }
        for e in pf
            .sections
            .iter()
            .flat_map(|s| &s.params)
            .filter(|e| e.name == "map_start_pose")
        {
            // An empty list means "not set" (slam_toolbox then uses `map_start_at_dock`).
            let n = match &e.value {
                ParamValue::DoubleArray(v) => v.len(),
                ParamValue::IntArray(v) => v.len(),
                _ => continue,
            };
            if n != 3 {
                out.push(Diagnostic::new("H003", e.value_loc, format!("slam_toolbox `map_start_pose` has {n} values; it must be `[x, y, theta]`, otherwise slam_toolbox logs \"Incorrect number of arguments for map starting pose\" and does not load the serialized map")));
            }
        }
    }
}

impl Agent for LocalizationAgent {
    fn id(&self) -> &'static str {
        "localization"
    }
    fn title(&self) -> &'static str {
        "State estimation and SLAM configuration"
    }
    fn inputs(&self) -> &'static [FileKind] {
        use FileKind as K;
        &[
            K::Manifest,
            K::CMakeLists,
            K::SetupPy,
            K::SetupCfg,
            K::LaunchPy,
            K::LaunchXml,
            K::LaunchYaml,
            K::ParamYaml,
            K::Cpp,
            K::Python,
            K::Other,
            K::Urdf,
        ]
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.ix.param_files.values().any(|pf| {
            pf.sections
                .iter()
                .flat_map(|s| &s.params)
                .any(|e| sensor_key(&e.name).is_some() || e.name == "map_start_pose")
        }) || cx
            .graph
            .instances()
            .any(|(_, _, n)| default_base(n).is_some())
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        default_base_frames(cx, out);
        slam_start_pose(cx, out);
        let mut files: Vec<&FileId> = cx.ix.param_files.keys().collect();
        files.sort();
        for &f in files {
            if cx.config.is_test_path(&cx.ix.file(f).rel_path) {
                continue;
            }
            for sec in &cx.ix.param_files[&f].sections {
                let get = |k: &str| sec.params.iter().find(|e| e.name == k);
                for e in &sec.params {
                    let Some(sensor) = sensor_key(&e.name) else {
                        continue;
                    };
                    let flags: Option<Vec<bool>> = match &e.value {
                        ParamValue::BoolArray(v) => Some(v.clone()),
                        ParamValue::EmptyArray => Some(Vec::new()),
                        _ => None,
                    };
                    if let Some(v) = flags {
                        if v.len() != 15 {
                            out.push(
                                Diagnostic::new("H001", e.value_loc, format!("`{}` has {} entries, but robot_localization reads 15 by position (x y z, roll pitch yaw, their velocities, then ax ay az) without checking the size, so the filter fuses the wrong variables", e.name, v.len()))
                                    .help("Write exactly 15 `true`/`false` values, five rows of three."),
                            );
                        } else if v.iter().all(|b| !b) {
                            out.push(Diagnostic::new("H001", e.value_loc, format!("`{}` is all false: the filter subscribes to `{sensor}` but never uses it", e.name)));
                        }
                    }
                    let on = |k: String| get(&k).and_then(|x| x.value.as_bool()) == Some(true);
                    if on(format!("{sensor}_differential")) && on(format!("{sensor}_relative")) {
                        let loc =
                            get(&format!("{sensor}_relative")).map_or(e.key_loc, |x| x.key_loc);
                        out.push(Diagnostic::new("H001", loc, format!("`{sensor}_differential` and `{sensor}_relative` are both true; robot_localization logs \"Using differential mode\" and ignores `{sensor}_relative`")));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    #[test]
    fn sensor_lists() {
        let y = "ekf_filter_node:\n  ros__parameters:\n    odom0_config: [true, true, false, false, false, true, false, false, false, false, false, true, false, false]\n    imu0_config: [false, false, false, false, false, false, false, false, false, false, false, false, false, false, false]\n    imu0_differential: true\n    imu0_relative: true\n    pose0_config: [true, true, false, false, false, true, false, false, false, false, false, false, false, false, false]\n";
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
            ("p/config/ekf.yaml", y),
        ]);
        let h: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "H001")
            .map(|x| x.message.as_str())
            .collect();
        assert_eq!(h.len(), 3, "{h:#?}");
        assert!(h.iter().any(|m| m.contains("has 14 entries")));
        assert!(h.iter().any(|m| m.contains("all false")));
        assert!(h.iter().any(|m| m.contains("both true")));
    }
}

#[cfg(test)]
mod config_tests {
    use crate::config::Config;
    use crate::engine::{Options, analyze};

    /// One simulation workspace planting A005-A007, U005, U006, V006, C013, N011, H002, H003.
    #[test]
    fn jazzy_configuration_rules() {
        let urdf = r#"<robot name="r"><link name="base_link"/><link name="wheel"/><link name="finger"/>
<joint name="wheel_joint" type="continuous"><parent link="base_link"/><child link="wheel"/></joint>
<joint name="finger_joint" type="prismatic"><parent link="base_link"/><child link="finger"/><limit lower="0" upper="0.1" effort="1" velocity="1"/></joint>
<gazebo reference="weel"><mu1>1.0</mu1></gazebo>
<gazebo reference="wheel"><mu1>1.0</mu1></gazebo>
<gazebo><plugin name="dd" filename="libgazebo_ros_diff_drive.so"/></gazebo>
<ros2_control name="s" type="system"><hardware><plugin>mock_components/GenericSystem</plugin></hardware>
<joint name="wheel_joint"><command_interface name="velocity"/><state_interface name="position"/></joint>
<joint name="finger_joint"><param name="mimic">wheel_joint</param><state_interface name="position"/></joint>
</ros2_control></robot>"#;
        let launch = "import os\nfrom launch import LaunchDescription\nfrom launch.actions import ExecuteProcess\nfrom launch.substitutions import Command\nfrom launch_ros.actions import Node, ComposableNodeContainer, LoadComposableNodes\nfrom launch_ros.descriptions import ComposableNode\nfrom ament_index_python.packages import get_package_share_directory\ndef generate_launch_description():\n    share = get_package_share_directory('sim')\n    desc = Command(['xacro', os.path.join(share, 'urdf', 'r.urdf')])\n    return LaunchDescription([\n        Node(package='robot_state_publisher', executable='robot_state_publisher', parameters=[{'robot_description': desc}]),\n        ExecuteProcess(cmd=['ros2 run demo talker']),\n        ExecuteProcess(cmd=['ros2', 'run', 'demo', 'talker']),\n        ComposableNodeContainer(name='box', namespace='', package='rclcpp_components', executable='component_container'),\n        LoadComposableNodes(target_container='/my_box', composable_node_descriptions=[ComposableNode(package='demo', plugin='demo::Talker')]),\n        Node(package='ros_gz_sim', executable='create'),\n        Node(package='nav2_map_server', executable='map_server', parameters=[{'yaml_filename': os.path.join(share, 'maps', 'map.yaml')}]),\n    ])\n";
        let files = [
            (
                "sim/package.xml",
                "<package format=\"3\"><name>sim</name><export><build_type>ament_cmake</build_type></export></package>",
            ),
            (
                "sim/CMakeLists.txt",
                "project(sim)\ninstall(DIRECTORY launch urdf maps config DESTINATION share/${PROJECT_NAME})\n",
            ),
            ("sim/urdf/r.urdf", urdf),
            ("sim/launch/sim.launch.py", launch),
            (
                "sim/launch/loc.launch.py",
                "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([Node(package='nav2_amcl', executable='amcl')])\n",
            ),
            (
                "sim/maps/map.yaml",
                "image: missing.pgm\nresolution: 0.05\norigin: [0.0, 0.0, 0.0]\n",
            ),
            (
                "sim/config/slam.yaml",
                "slam_toolbox:\n  ros__parameters:\n    mode: localization\n    map_start_pose: [1.0, 2.0]\n",
            ),
            (
                "sim/config/ompl_planning.yaml",
                "planning_plugin: ompl_interface/OMPLPlanner\nrequest_adapters: >-\n  default_planner_request_adapters/AddTimeOptimalParameterization\n",
            ),
        ];
        let dir = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, text).unwrap();
        }
        let opts = Options {
            distro: Some("jazzy".into()),
            ..Default::default()
        };
        let d = analyze(dir.path(), &Config::default(), &opts).diagnostics;
        let count = |r: &str| d.iter().filter(|x| x.rule == r).count();
        for (r, n) in [
            ("A005", 1),
            ("A006", 1),
            ("A007", 1),
            ("U005", 1),
            ("U006", 1),
            ("V006", 1),
            ("C013", 1),
            ("N011", 1),
            ("H002", 1),
            ("H003", 1),
        ] {
            assert_eq!(
                count(r),
                n,
                "{r}: {:#?}",
                d.iter().map(|x| (x.rule, &x.message)).collect::<Vec<_>>()
            );
        }
        let v006 = d.iter().find(|x| x.rule == "V006").unwrap();
        assert_eq!(
            v006.fix.as_ref().unwrap().edits[0].replacement,
            "planning_plugins: [ompl_interface/OMPLPlanner]"
        );
    }
}
