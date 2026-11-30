//! `rosfix sarif merge`: one SARIF file from rosfix and the other checkers a ROS 2
//! workspace runs (clang-tidy, the ament linters, check_urdf), one run per tool.
//!
//! The other tools' outputs are read, never run, so nothing new has to be installed.
//! Inputs are `TOOL=FILE`:
//! - a `.sarif` file (any tool) has its runs copied unchanged;
//! - `check_urdf=OUTPUT@ROBOT.urdf`: each `Error:` line becomes an error on the URDF;
//! - anything else is compiler-style text, one finding per `path:line[:col]: message` line,
//!   with an optional `error:`/`warning:`/`note:` and a trailing `[check-name]` (clang-tidy,
//!   ament_flake8, ament_cpplint, ament_xmllint, gcc).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Input {
    pub tool: String,
    pub file: PathBuf,
    /// check_urdf only: the URDF the output is about.
    pub subject: Option<String>,
}

pub fn parse_input(s: &str) -> Result<Input, String> {
    if s.ends_with(".sarif") && !s.contains('=') {
        return Ok(Input {
            tool: "sarif".into(),
            file: s.into(),
            subject: None,
        });
    }
    let (tool, rest) = s
        .split_once('=')
        .ok_or_else(|| format!("`{s}`: expected TOOL=FILE or a .sarif file"))?;
    let (file, subject) = match rest.split_once('@') {
        Some((f, u)) if tool == "check_urdf" => (f, Some(u.to_string())),
        _ if tool == "check_urdf" => {
            return Err(format!("`{s}`: check_urdf needs OUTPUT@ROBOT.urdf"))
        }
        _ => (rest, None),
    };
    Ok(Input {
        tool: tool.to_string(),
        file: file.into(),
        subject,
    })
}

/// A path as SARIF wants it: relative to `root` when inside it, with `/` separators.
fn uri(path: &str, root: &Path) -> String {
    let p = Path::new(path);
    let rel = p.strip_prefix(root).unwrap_or(p);
    rel.to_string_lossy().replace('\\', "/")
}

fn result(rule: &str, level: &str, msg: &str, path: &str, line: u64, col: Option<u64>) -> Value {
    let mut region = json!({"startLine": line.max(1)});
    if let Some(c) = col {
        region["startColumn"] = json!(c.max(1));
    }
    json!({
        "ruleId": rule,
        "level": level,
        "message": {"text": msg},
        "locations": [{"physicalLocation": {
            "artifactLocation": {"uri": path, "uriBaseId": "%SRCROOT%"},
            "region": region,
        }}],
    })
}

fn run(tool: &str, results: Vec<Value>) -> Value {
    let mut rules: Vec<&str> = results
        .iter()
        .filter_map(|r| r["ruleId"].as_str())
        .collect();
    rules.sort();
    rules.dedup();
    json!({
        "tool": {"driver": {
            "name": tool,
            "rules": rules.iter().map(|r| json!({"id": r})).collect::<Vec<_>>(),
        }},
        "originalUriBaseIds": {"%SRCROOT%": {"uri": "file:///"}},
        "results": results,
    })
}

/// One `path:line[:col]: [severity:] message [check]` line.
fn compiler_line(tool: &str, line: &str, root: &Path) -> Option<Value> {
    // A Windows drive letter is part of the path, not a separator.
    let skip =
        if line.len() > 2 && line.as_bytes()[1] == b':' && line.as_bytes()[0].is_ascii_alphabetic()
        {
            2
        } else {
            0
        };
    let mut parts = line[skip..].splitn(4, ':');
    let path = format!("{}{}", &line[..skip], parts.next()?);
    let lno: u64 = parts.next()?.trim().parse().ok()?;
    let third = parts.next()?;
    let (col, rest) = match third.trim().parse::<u64>() {
        Ok(c) => (Some(c), parts.next().unwrap_or("").to_string()),
        Err(_) => (
            None,
            [third, parts.next().unwrap_or("")]
                .iter()
                .filter(|s| !s.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(":"),
        ),
    };
    if path.trim().is_empty() || path.contains(' ') && !Path::new(path.trim()).exists() {
        return None;
    }
    let mut msg = rest.trim().to_string();
    let mut level = "warning";
    for (word, l) in [
        ("fatal error:", "error"),
        ("error:", "error"),
        ("warning:", "warning"),
        ("note:", "note"),
        ("info:", "note"),
    ] {
        if let Some(m) = msg.strip_prefix(word) {
            level = l;
            msg = m.trim().to_string();
            break;
        }
    }
    if level == "note" && tool == "clang-tidy" {
        return None; // clang-tidy notes explain the preceding warning
    }
    // cpplint ends with a confidence, `[category] [3]`.
    if let Some(i) = msg.rfind(" [") {
        let tail = &msg[i + 2..];
        if tail.len() > 1
            && tail.ends_with(']')
            && tail[..tail.len() - 1].bytes().all(|b| b.is_ascii_digit())
        {
            msg = msg[..i].trim_end().to_string();
        }
    }
    let mut rule = tool.to_string();
    if msg.ends_with(']') {
        if let Some(i) = msg.rfind(" [") {
            let r = msg[i + 2..msg.len() - 1].trim().to_string();
            if !r.is_empty() && !r.contains(' ') {
                rule = r;
                msg = msg[..i].trim().to_string();
            }
        }
    }
    if msg.is_empty() {
        return None;
    }
    Some(result(
        &rule,
        level,
        &msg,
        &uri(path.trim(), root),
        lno,
        col,
    ))
}

pub fn merge(inputs: &[Input], root: &Path) -> Result<String, String> {
    let mut runs: Vec<Value> = Vec::new();
    for i in inputs {
        let text =
            std::fs::read_to_string(&i.file).map_err(|e| format!("{}: {e}", i.file.display()))?;
        if i.tool == "sarif" || i.file.extension().is_some_and(|e| e == "sarif") {
            let v: Value = serde_json::from_str(&text)
                .map_err(|e| format!("{}: not SARIF: {e}", i.file.display()))?;
            let r = v["runs"]
                .as_array()
                .ok_or_else(|| format!("{}: no `runs`", i.file.display()))?;
            runs.extend(r.iter().cloned());
        } else if i.tool == "check_urdf" {
            let urdf = uri(i.subject.as_deref().unwrap_or(""), root);
            let res = text
                .lines()
                .filter_map(|l| l.trim().strip_prefix("Error:"))
                .map(|m| result("check_urdf", "error", m.trim(), &urdf, 1, None))
                .collect();
            runs.push(run("check_urdf", res));
        } else {
            let res = text
                .lines()
                .filter_map(|l| compiler_line(&i.tool, l, root))
                .collect();
            runs.push(run(&i.tool, res));
        }
    }
    // Code scanning treats runs of one tool as one analysis: keep each tool once.
    let mut names: Vec<String> = Vec::new();
    for r in &runs {
        let n = r["tool"]["driver"]["name"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if names.contains(&n) {
            return Err(format!(
                "tool `{n}` appears twice; give each input its own TOOL name"
            ));
        }
        names.push(n);
    }
    Ok(serde_json::to_string_pretty(&json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": runs,
    }))
    .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiler_lines() {
        let root = Path::new("/ws");
        let r = compiler_line(
            "clang-tidy",
            "/ws/src/a.cpp:12:5: warning: use nullptr [modernize-use-nullptr]",
            root,
        )
        .unwrap();
        assert_eq!(r["ruleId"], "modernize-use-nullptr");
        assert_eq!(r["level"], "warning");
        assert_eq!(r["message"]["text"], "use nullptr");
        let loc = &r["locations"][0]["physicalLocation"];
        assert_eq!(loc["artifactLocation"]["uri"], "src/a.cpp");
        assert_eq!(loc["region"]["startLine"], 12);
        assert_eq!(loc["region"]["startColumn"], 5);
        assert!(compiler_line("clang-tidy", "/ws/a.cpp:3:1: note: expanded here", root).is_none());
        let f = compiler_line("ament_flake8", "pkg/x.py:4:80: E501 line too long", root).unwrap();
        assert_eq!(f["ruleId"], "ament_flake8");
        assert_eq!(f["message"]["text"], "E501 line too long");
        let c = compiler_line(
            "ament_cpplint",
            "src/b.cpp:7:  Missing space  [whitespace/comma] [3]",
            root,
        )
        .unwrap();
        assert_eq!(
            c["locations"][0]["physicalLocation"]["region"]["startLine"],
            7
        );
        assert_eq!(c["ruleId"], "whitespace/comma");
        assert_eq!(c["message"]["text"], "Missing space");
        assert!(compiler_line("x", "Summary: 3 errors", root).is_none());
        assert!(compiler_line("x", "", root).is_none());
    }

    #[test]
    fn inputs() {
        assert_eq!(parse_input("a.sarif").unwrap().tool, "sarif");
        let u = parse_input("check_urdf=out.txt@robot.urdf").unwrap();
        assert_eq!(u.subject.as_deref(), Some("robot.urdf"));
        assert!(parse_input("check_urdf=out.txt").is_err());
        assert!(parse_input("nofile").is_err());
    }
}
