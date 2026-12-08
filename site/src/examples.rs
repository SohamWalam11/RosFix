//! Example workspaces for the playground (the files under `site/examples/`).

use crate::data::WsFile;

pub struct Example {
    pub id: &'static str,
    pub title: &'static str,
    pub blurb: &'static str,
    files: &'static [(&'static str, &'static str)],
}

impl Example {
    pub fn files(&self) -> Vec<WsFile> {
        self.files
            .iter()
            .map(|(p, t)| WsFile {
                path: p.to_string(),
                text: t.to_string(),
            })
            .collect()
    }
}

macro_rules! ex {
    ($dir:literal, $($path:literal),+ $(,)?) => {
        &[$(($path, include_str!(concat!("../examples/", $dir, "/", $path)))),+]
    };
}

pub static EXAMPLES: &[Example] = &[
    Example {
        id: "typo",
        title: "Parameter typo",
        blurb: "A Python package whose YAML misspells a declared parameter (P003), plus packaging mistakes.",
        files: ex!(
            "typo",
            "demo_py/package.xml",
            "demo_py/setup.py",
            "demo_py/demo_py/talker.py",
            "demo_py/config/params.yaml",
            "demo_py/launch/demo.launch.py",
        ),
    },
    Example {
        id: "params",
        title: "Launch XML and parameter files",
        blurb: "An integer for a double (P004), `ros_parameters` with one underscore (P002) and an executable typo (L001).",
        files: ex!(
            "params",
            "robot/package.xml",
            "robot/setup.py",
            "robot/setup.cfg",
            "robot/robot/driver.py",
            "robot/robot/planner.py",
            "robot/config/driver.yaml",
            "robot/config/planner.yaml",
            "robot/launch/robot.launch.xml",
        ),
    },
    Example {
        id: "nav2",
        title: "Nav2 plugin name",
        blurb: "A misspelled Nav2 controller plugin type (N002), checked against the embedded Jazzy knowledge pack.",
        files: ex!(
            "nav2",
            "bringup/package.xml",
            "bringup/CMakeLists.txt",
            "bringup/config/nav2.yaml",
            "bringup/launch/nav.launch.py",
        ),
    },
];
