//! Localization agent: robot_localization and slam_toolbox configuration.
//!
//! - H001 a robot_localization sensor `<topic>N_config` list that is not 15 booleans
//!   (x, y, z, roll, pitch, yaw, their velocities, then linear accelerations). The node
//!   declares it without a size check, so a missing comma or entry shifts every later
//!   field, and the filter fuses the wrong variables. Also reported: a list with every entry
//!   false (the sensor is subscribed but never used), and `_differential` together with
//!   `_relative` on one sensor (robot_localization then ignores `_relative`).
//!
//! Parameter files are read directly, whatever node loads them: these names are specific to
//! robot_localization.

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

impl Agent for LocalizationAgent {
    fn id(&self) -> &'static str {
        "localization"
    }
    fn title(&self) -> &'static str {
        "State estimation and SLAM configuration"
    }
    fn inputs(&self) -> &'static [FileKind] {
        &[FileKind::ParamYaml]
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.ix.param_files.values().any(|pf| {
            pf.sections
                .iter()
                .flat_map(|s| &s.params)
                .any(|e| sensor_key(&e.name).is_some())
        })
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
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
