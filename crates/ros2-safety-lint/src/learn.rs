//! Learning from accepted fixes: which rules' fixes this user writes and keeps.
//!
//! Every `fix --write` records the keys of the findings it fixed, and every later scan of the
//! same workspace records which of those came back (see [`crate::history::note_fixes`]). A
//! rule whose fixes were written several times and never came back is *trusted*:
//! `rosfix fix --write --trusted` writes only those, so routine repairs can run unattended
//! while everything else still waits for review. Only the local history is read.

use crate::history::Entry;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

/// Fixes written before a rule is trusted.
pub const MIN_APPLIED: usize = 3;

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Record {
    /// Distinct findings fixed by `fix --write`.
    pub applied: usize,
    /// Of those, how many came back in a later scan.
    pub reverted: usize,
}

impl Record {
    pub fn trusted(&self) -> bool {
        self.applied >= MIN_APPLIED && self.reverted == 0
    }
}

/// Per-rule record over the whole history (all workspaces).
pub fn records(history: &[Entry]) -> BTreeMap<String, Record> {
    let mut applied: HashSet<&str> = HashSet::new();
    let mut reverted: HashSet<&str> = HashSet::new();
    for s in history.iter().filter_map(|e| e.scan.as_ref()) {
        applied.extend(s.fixed.iter().map(String::as_str));
        reverted.extend(s.reverted.iter().map(String::as_str));
    }
    let rule = |k: &str| k.split(':').next().unwrap_or_default().to_string();
    let mut out: BTreeMap<String, Record> = BTreeMap::new();
    for k in &applied {
        out.entry(rule(k)).or_default().applied += 1;
    }
    for k in reverted.iter().filter(|k| applied.contains(*k)) {
        out.entry(rule(k)).or_default().reverted += 1;
    }
    out
}

/// The rules whose fixes `--trusted` writes.
pub fn trusted_rules(history: &[Entry]) -> HashSet<String> {
    records(history)
        .into_iter()
        .filter(|(_, r)| r.trusted())
        .map(|(id, _)| id)
        .collect()
}

/// One line per rule that has a record, for the end of `rosfix fix`.
pub fn text(records: &BTreeMap<String, Record>, rules_now: &HashSet<&str>) -> String {
    let mut s = String::new();
    for (id, r) in records
        .iter()
        .filter(|(id, _)| rules_now.contains(id.as_str()))
    {
        let state = if r.trusted() {
            "trusted"
        } else if r.reverted > 0 {
            "not trusted: some came back"
        } else {
            "not trusted yet"
        };
        s += &format!(
            "  {id}: {} written earlier, {} came back ({state})\n",
            r.applied, r.reverted
        );
    }
    if !s.is_empty() {
        s.insert_str(
            0,
            "rosfix: your earlier fixes (`fix --write --trusted` writes only trusted rules):\n",
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Scan, finding_key};

    fn entry(fixed: &[(&str, &str)], reverted: &[(&str, &str)]) -> Entry {
        Entry {
            ts: 0,
            command: "fix".into(),
            scan: Some(Scan {
                workspace: "/ws".into(),
                fixed: fixed.iter().map(|(r, m)| finding_key(r, m)).collect(),
                reverted: reverted.iter().map(|(r, m)| finding_key(r, m)).collect(),
                ..Default::default()
            }),
        }
    }

    #[test]
    fn trust_needs_several_kept_fixes() {
        let h = vec![
            entry(&[("P003", "a"), ("P003", "b"), ("L002", "x")], &[]),
            entry(&[("P003", "c"), ("L002", "y"), ("L002", "z")], &[]),
            // The L002 fix for `x` came back; the same P003 key twice counts once.
            entry(&[("P003", "c")], &[("L002", "x")]),
            entry(&[], &[("L002", "x")]),
        ];
        let r = records(&h);
        assert_eq!(
            r["P003"],
            Record {
                applied: 3,
                reverted: 0
            }
        );
        assert_eq!(
            r["L002"],
            Record {
                applied: 3,
                reverted: 1
            }
        );
        let t = trusted_rules(&h);
        assert!(t.contains("P003") && !t.contains("L002"));
        let shown = text(&r, &HashSet::from(["P003"]));
        assert!(shown.contains("P003: 3 written earlier, 0 came back (trusted)"));
        assert!(!shown.contains("L002"));
        assert_eq!(text(&r, &HashSet::new()), "");
    }

    #[test]
    fn keys_are_stable_and_carry_no_text() {
        let k = finding_key("P003", "parameter `fram` is not declared");
        assert_eq!(k, finding_key("P003", "parameter `fram` is not declared"));
        assert!(k.starts_with("P003:") && !k.contains("fram"));
        assert_ne!(k, finding_key("P004", "parameter `fram` is not declared"));
    }
}
