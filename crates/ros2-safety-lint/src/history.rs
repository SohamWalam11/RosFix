//! Local usage history for `rosfix dashboard`.
//!
//! Every command run appends one JSON line to `<cache>/history.jsonl` (see
//! [`crate::pack::cache_root`]): the command, and for commands that analyse a workspace, the
//! workspace path, the number of findings per severity and per rule, and the fixes written.
//! Nothing else is recorded and nothing leaves the machine. `ROSFIX_NO_HISTORY=1` turns
//! recording off; deleting the file clears the history.

use crate::engine::Analysis;
use crate::rules::Severity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// Above this size the file is rewritten with its newer half, so it never grows without bound.
const MAX_BYTES: u64 = 4 << 20;

/// One analysed workspace: the scan part of an [`Entry`].
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Scan {
    pub workspace: String,
    pub errors: usize,
    pub warnings: usize,
    pub notes: usize,
    /// Findings per rule ID.
    pub rules: BTreeMap<String, usize>,
    /// Verified fixes written to disk by this run.
    pub fixes_written: usize,
    /// Keys (`RULE:hash`, see [`finding_key`]) of the findings those fixes removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fixed: Vec<String>,
    /// Keys of findings in this scan that an earlier `fix --write` had removed: the fix was
    /// undone (or the problem came back).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reverted: Vec<String>,
}

/// A short, stable key for a finding: its rule and a hash of rule and message. Only the hash
/// is stored, so the history carries no file contents or names.
pub fn finding_key(rule: &str, message: &str) -> String {
    // FNV-1a, 64 bit: stable across runs and Rust versions (unlike DefaultHasher).
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in rule.bytes().chain([0]).chain(message.bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{rule}:{h:016x}")
}

/// Fills in `fixed` (from the fixes this run wrote) and `reverted` (current findings that an
/// earlier run of the same workspace had fixed) of `scan`.
pub fn note_fixes(
    scan: &mut Scan,
    a: &Analysis,
    written: &[(&'static str, String)],
    history: &[Entry],
) {
    scan.fixed = written.iter().map(|(r, m)| finding_key(r, m)).collect();
    let before: std::collections::HashSet<&str> = history
        .iter()
        .filter_map(|e| e.scan.as_ref())
        .filter(|s| s.workspace == scan.workspace)
        .flat_map(|s| s.fixed.iter().map(String::as_str))
        .collect();
    if before.is_empty() {
        return;
    }
    let now_fixed: std::collections::HashSet<&str> =
        scan.fixed.iter().map(String::as_str).collect();
    scan.reverted = a
        .diagnostics
        .iter()
        .map(|d| finding_key(d.rule, &d.message))
        .filter(|k| before.contains(k.as_str()) && !now_fixed.contains(k.as_str()))
        .collect();
    scan.reverted.sort();
    scan.reverted.dedup();
}

impl Scan {
    pub fn findings(&self) -> usize {
        self.errors + self.warnings + self.notes
    }
}

/// One recorded run.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Seconds since the Unix epoch.
    pub ts: u64,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan: Option<Scan>,
}

/// The scan of the current run, recorded together with its command by [`record`].
static PENDING: Mutex<Option<Scan>> = Mutex::new(None);

/// The history file, unless recording is turned off or there is no cache directory.
pub fn path() -> Option<PathBuf> {
    let off = std::env::var("ROSFIX_NO_HISTORY").is_ok_and(|v| !v.is_empty() && v != "0");
    if off {
        return None;
    }
    Some(crate::pack::cache_root()?.join("history.jsonl"))
}

/// The scan summary of an analysis; `fixes_written` is the number of fixes written to disk.
pub fn scan_of(a: &Analysis, fixes_written: usize) -> Scan {
    let root = std::fs::canonicalize(&a.index.root).unwrap_or_else(|_| a.index.root.clone());
    let root = root.display().to_string();
    let mut s = Scan {
        // Windows' canonical form starts with the verbatim prefix `\\?\`.
        workspace: root.strip_prefix(r"\\?\").unwrap_or(&root).to_string(),
        fixes_written,
        ..Default::default()
    };
    for d in &a.diagnostics {
        match d.severity {
            Severity::Error => s.errors += 1,
            Severity::Warning => s.warnings += 1,
            Severity::Info => s.notes += 1,
        }
        *s.rules.entry(d.rule.to_string()).or_default() += 1;
    }
    s
}

/// Remembers the scan of this run, to be recorded with its command.
pub fn note_scan(scan: Scan) {
    if let Ok(mut p) = PENDING.lock() {
        *p = Some(scan);
    }
}

/// Appends this run (its command and any noted scan) to the history. Failures are ignored:
/// the history must never make a run fail.
pub fn record(command: &str) {
    let scan = PENDING.lock().ok().and_then(|mut p| p.take());
    let Some(file) = path() else { return };
    let entry = Entry {
        ts: now(),
        command: command.to_string(),
        scan,
    };
    let Ok(line) = serde_json::to_string(&entry) else {
        return;
    };
    let _ = append(&file, &line);
}

fn append(file: &PathBuf, line: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_BYTES) {
        let text = std::fs::read_to_string(file)?;
        let lines: Vec<&str> = text.lines().collect();
        let keep = lines[lines.len() / 2..].join("\n") + "\n";
        let tmp = file.with_extension("jsonl.tmp");
        std::fs::write(&tmp, keep)?;
        std::fs::rename(&tmp, file)?;
    }
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)?;
    writeln!(f, "{line}")
}

/// Every recorded run, oldest first. Lines that do not parse are skipped.
pub fn load() -> Vec<Entry> {
    let Some(file) = path() else {
        return Vec::new();
    };
    parse(&std::fs::read_to_string(file).unwrap_or_default())
}

pub fn parse(text: &str) -> Vec<Entry> {
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Seconds since the Unix epoch.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `YYYY-MM-DD HH:MM` (UTC) of a Unix timestamp.
pub fn utc(ts: u64) -> String {
    let days = (ts / 86_400) as i64;
    let secs = ts % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_utc_dates() {
        assert_eq!(utc(0), "1970-01-01 00:00");
        assert_eq!(utc(1_795_996_800), "2026-11-30 00:00");
        assert_eq!(utc(951_782_400 + 3_661), "2000-02-29 01:01");
    }

    #[test]
    fn skips_lines_that_do_not_parse() {
        let e = Entry {
            ts: 1,
            command: "check".into(),
            scan: Some(Scan {
                workspace: "/ws".into(),
                errors: 1,
                ..Default::default()
            }),
        };
        let text = format!(
            "{}\nnot json\n{{\"ts\":2,\"command\":\"rules\"}}\n",
            serde_json::to_string(&e).unwrap()
        );
        let got = parse(&text);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], e);
        assert_eq!(got[1].scan, None);
    }
}
