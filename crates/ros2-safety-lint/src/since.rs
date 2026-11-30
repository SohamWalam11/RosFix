//! `--since <ref>`: report only findings that involve files changed since a git revision
//! (committed, staged, unstaged and untracked), for quiet checks on pull requests.
//!
//! The whole workspace is still analysed, because a change in one file shows up in another (a
//! dependency removed from package.xml is reported where the package is used). A finding is
//! kept when its own location or one of its related locations is in a changed file.

use crate::engine::Analysis;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| format!("--since needs git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Files changed since `rev`, relative to `root` with `/` separators.
pub fn changed_files(root: &Path, rev: &str) -> Result<HashSet<String>, String> {
    if rev.starts_with('-') {
        return Err(format!("--since: `{rev}` is not a revision"));
    }
    // `--relative` makes paths relative to `root` and leaves out files outside it.
    let mut files: HashSet<String> = git(
        root,
        &[
            "diff",
            "--name-only",
            "--relative",
            "--no-renames",
            rev,
            "--",
        ],
    )?
    .lines()
    .chain(git(root, &["ls-files", "--others", "--exclude-standard"])?.lines())
    .map(|l| l.trim().replace('\\', "/"))
    .filter(|l| !l.is_empty())
    .collect();
    files.remove("");
    Ok(files)
}

/// Keeps the findings that involve a changed file; returns how many were hidden.
pub fn retain_changed(a: &mut Analysis, changed: &HashSet<String>) -> usize {
    let before = a.diagnostics.len();
    let touched = |file: crate::source::FileId| changed.contains(&a.index.file(file).rel_path);
    let keep: Vec<bool> = a
        .diagnostics
        .iter()
        .map(|d| touched(d.loc.file) || d.related.iter().any(|r| touched(r.loc.file)))
        .collect();
    let mut i = 0;
    a.diagnostics.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    before - a.diagnostics.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn keeps_only_findings_in_changed_files() {
        if Command::new("git").arg("--version").output().is_err() {
            return; // no git on this machine
        }
        let dir = tempfile::tempdir().unwrap();
        let ws = dir.path();
        let pkg = |name: &str| {
            format!(
                r#"<package format="3"><name>{name}</name><version>0.0.0</version>
<description>d</description><maintainer email="a@b.c">a</maintainer><license>MIT</license>
<export><build_type>ament_python</build_type></export></package>"#
            )
        };
        // Two packages, each with a launch file that imports launch_ros without declaring it.
        let launch = r#"from launch import LaunchDescription
from launch_ros.actions import Node

def generate_launch_description():
    return LaunchDescription([])
"#;
        for p in ["old_pkg", "new_pkg"] {
            std::fs::create_dir_all(ws.join(p).join("launch")).unwrap();
            std::fs::write(ws.join(p).join("package.xml"), pkg(p)).unwrap();
        }
        std::fs::write(ws.join("old_pkg/launch/a.launch.py"), launch).unwrap();
        run(ws, &["init", "-q"]);
        run(
            ws,
            &["-c", "user.name=t", "-c", "user.email=t@t", "add", "-A"],
        );
        run(
            ws,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "commit",
                "-q",
                "-m",
                "base",
            ],
        );
        // After the base commit: a new, untracked launch file in the other package.
        std::fs::write(ws.join("new_pkg/launch/b.launch.py"), launch).unwrap();

        let changed = changed_files(ws, "HEAD").unwrap();
        assert_eq!(
            changed,
            HashSet::from(["new_pkg/launch/b.launch.py".to_string()])
        );
        let mut a = crate::engine::analyze(
            ws,
            &crate::config::Config::default(),
            &crate::engine::Options::default(),
        );
        let total = a.diagnostics.len();
        let hidden = retain_changed(&mut a, &changed);
        assert!(total >= 2 && hidden >= 1, "{:#?}", a.diagnostics);
        assert!(!a.diagnostics.is_empty());
        for d in &a.diagnostics {
            assert!(a.index.file(d.loc.file).rel_path.starts_with("new_pkg/"));
        }
        // The kept finding is the real one (undeclared launch_ros), not a parse error.
        assert!(
            a.diagnostics.iter().all(|d| d.rule == "L002"),
            "{:#?}",
            a.diagnostics
        );
        assert!(changed_files(ws, "--evil").is_err());
    }
}
