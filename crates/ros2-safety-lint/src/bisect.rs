//! `rosfix bisect RULE`: find the commit that introduced a finding.
//!
//! Walks the first-parent history between a good and a bad revision in a temporary, detached
//! git worktree (the user's checkout is never touched) and binary-searches for the first
//! commit at which the rule reports something. It assumes the usual bisect shape: absent up to
//! some commit, present from it on. Each step is a full analysis of that revision.

use crate::engine::Analysis;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("bisect needs git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn is_revision(rev: &str) -> Result<(), String> {
    if rev.is_empty() || rev.starts_with('-') {
        return Err(format!("`{rev}` is not a revision"));
    }
    Ok(())
}

/// The findings of `rule` (optionally only those whose location contains `file`), as
/// `path:line  message` lines.
pub fn matching(a: &Analysis, rule: &str, file: Option<&str>) -> Vec<String> {
    a.diagnostics
        .iter()
        .filter(|d| d.rule.eq_ignore_ascii_case(rule))
        .map(|d| (crate::why::at(a, d.loc), &d.message))
        .filter(|(at, _)| file.is_none_or(|f| at.contains(f)))
        .map(|(at, m)| format!("{at}  {m}"))
        .collect()
}

#[derive(Debug, Serialize)]
pub struct Commit {
    pub sha: String,
    pub date: String,
    pub subject: String,
}

#[derive(Debug, Serialize)]
pub struct Bisection {
    pub rule: String,
    /// The first commit at which the rule reports something.
    pub first_bad: Commit,
    /// Its parent on the first-parent line, where nothing was reported (None: the root commit).
    pub last_good: Option<Commit>,
    /// The findings at `first_bad`.
    pub findings: Vec<String>,
    /// Revisions analysed, in order: (short sha, findings).
    pub tested: Vec<(String, usize)>,
    pub candidates: usize,
}

/// A detached worktree that is removed again on drop.
struct Scratch {
    repo: PathBuf,
    dir: PathBuf,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = git(
            &self.repo,
            &["worktree", "remove", "--force", &self.dir.to_string_lossy()],
        );
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = git(&self.repo, &["worktree", "prune"]);
    }
}

fn commit(repo: &Path, sha: &str) -> Result<Commit, String> {
    let line = git(repo, &["log", "-1", "--format=%h%x09%as%x09%s", sha])?;
    let mut parts = line.splitn(3, '\t');
    Ok(Commit {
        sha: parts.next().unwrap_or_default().to_string(),
        date: parts.next().unwrap_or_default().to_string(),
        subject: parts.next().unwrap_or_default().to_string(),
    })
}

/// Bisects `rule` in the workspace at `root` between `good` (default: the start of history)
/// and `bad`. `analyse` runs one analysis of a checked-out workspace directory.
pub fn bisect(
    root: &Path,
    rule: &str,
    file: Option<&str>,
    good: Option<&str>,
    bad: &str,
    mut analyse: impl FnMut(&Path) -> Analysis,
) -> Result<Bisection, String> {
    is_revision(bad)?;
    if let Some(g) = good {
        is_revision(g)?;
    }
    let top = PathBuf::from(git(root, &["rev-parse", "--show-toplevel"])?);
    let prefix = git(root, &["rev-parse", "--show-prefix"])?;
    let bad_sha = git(
        &top,
        &["rev-parse", "--verify", &format!("{bad}^{{commit}}")],
    )?;
    let range = match good {
        Some(g) => {
            let g = git(&top, &["rev-parse", "--verify", &format!("{g}^{{commit}}")])?;
            format!("{g}..{bad_sha}")
        }
        None => bad_sha.clone(),
    };
    // Oldest first; the last one is `bad`.
    let list: Vec<String> = git(&top, &["rev-list", "--first-parent", "--reverse", &range])?
        .lines()
        .map(str::to_string)
        .collect();
    if list.is_empty() {
        return Err(format!(
            "no commits between {} and {bad}",
            good.unwrap_or("")
        ));
    }

    let dir = std::env::temp_dir().join(format!("rosfix-bisect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    git(
        &top,
        &[
            "worktree",
            "add",
            "--detach",
            "--quiet",
            &dir.to_string_lossy(),
            &bad_sha,
        ],
    )?;
    let scratch = Scratch {
        repo: top.clone(),
        dir: dir.clone(),
    };
    let ws = scratch.dir.join(&prefix);
    let mut tested = Vec::new();
    let mut probe = |sha: &str| -> Result<Vec<String>, String> {
        git(
            &scratch.dir,
            &["checkout", "--quiet", "--detach", "--force", sha],
        )?;
        let found = if ws.is_dir() {
            matching(&analyse(&ws), rule, file)
        } else {
            Vec::new() // the workspace did not exist yet
        };
        tested.push((sha[..sha.len().min(10)].to_string(), found.len()));
        Ok(found)
    };

    let at_bad = probe(&bad_sha)?;
    if at_bad.is_empty() {
        return Err(format!(
            "{rule} reports nothing at {bad}; nothing to bisect"
        ));
    }
    if let Some(g) = good {
        let g_sha = git(&top, &["rev-parse", &format!("{g}^{{commit}}")])?;
        if !probe(&g_sha)?.is_empty() {
            return Err(format!(
                "{rule} already reports findings at {g}; pass an older --good revision"
            ));
        }
    }
    // Invariant: everything before `lo` is good (or before the range), `hi` is bad.
    let (mut lo, mut hi) = (0usize, list.len() - 1);
    let mut findings = at_bad;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let found = probe(&list[mid])?;
        if found.is_empty() {
            lo = mid + 1;
        } else {
            hi = mid;
            findings = found;
        }
    }
    let first = &list[hi];
    let parent = git(
        &top,
        &["rev-parse", "--verify", "--quiet", &format!("{first}^1")],
    )
    .ok();
    drop(probe);
    let out = Bisection {
        rule: rule.to_uppercase(),
        first_bad: commit(&top, first)?,
        last_good: parent.as_deref().map(|p| commit(&top, p)).transpose()?,
        findings,
        candidates: list.len(),
        tested,
    };
    drop(scratch);
    Ok(out)
}

pub fn text(b: &Bisection) -> String {
    let mut s = format!(
        "{} first reported at {} ({}) {}\n",
        b.rule, b.first_bad.sha, b.first_bad.date, b.first_bad.subject
    );
    match &b.last_good {
        Some(c) => s += &format!("  last clean: {} ({}) {}\n", c.sha, c.date, c.subject),
        None => s += "  last clean: none (reported since the first commit)\n",
    }
    for f in &b.findings {
        s += &format!("  {f}\n");
    }
    s += &format!(
        "  {} revision(s) analysed out of {} candidate(s)\n  show the change: git show {}\n",
        b.tested.len(),
        b.candidates,
        b.first_bad.sha
    );
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn finds_the_commit_that_introduced_the_finding() {
        if Command::new("git").arg("--version").output().is_err() {
            return; // no git on this machine
        }
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        // The workspace is a sub-folder of the repository, as in many robot repos.
        let ws = repo.join("ros_ws");
        std::fs::create_dir_all(ws.join("demo/launch")).unwrap();
        std::fs::write(
            ws.join("demo/package.xml"),
            r#"<package format="3"><name>demo</name><version>0.0.0</version>
<description>d</description><maintainer email="a@b.c">a</maintainer><license>MIT</license>
<export><build_type>ament_python</build_type></export></package>"#,
        )
        .unwrap();
        run(repo, &["init", "-q"]);
        let commit_all = |msg: &str| {
            run(repo, &["add", "-A"]);
            run(repo, &["commit", "-q", "--allow-empty", "-m", msg]);
        };
        commit_all("package");
        commit_all("docs");
        // Imports launch_ros without declaring it: L002.
        std::fs::write(
            ws.join("demo/launch/a.launch.py"),
            "from launch import LaunchDescription\nfrom launch_ros.actions import Node\n\n\
             def generate_launch_description():\n    return LaunchDescription([])\n",
        )
        .unwrap();
        commit_all("add launch file");
        commit_all("tidy");
        commit_all("more");

        let analyse = |p: &Path| {
            crate::engine::analyze(
                p,
                &crate::config::Config::default(),
                &crate::engine::Options::default(),
            )
        };
        let b = bisect(&ws, "l002", None, None, "HEAD", analyse).unwrap();
        assert_eq!(b.first_bad.subject, "add launch file");
        assert_eq!(b.last_good.as_ref().unwrap().subject, "docs");
        assert!(b.findings[0].contains("demo/launch/a.launch.py"), "{b:?}");
        assert_eq!(b.candidates, 5);
        assert!(b.tested.len() <= 4);
        // The scratch worktree is gone again.
        assert_eq!(git(repo, &["worktree", "list"]).unwrap().lines().count(), 1);
        // With a good revision that already has the finding.
        assert!(bisect(&ws, "L002", None, Some("HEAD~1"), "HEAD", analyse).is_err());
        // Nothing at bad.
        assert!(bisect(&ws, "P003", None, None, "HEAD", analyse).is_err());
        assert!(bisect(&ws, "L002", None, None, "--evil", analyse).is_err());
    }
}
