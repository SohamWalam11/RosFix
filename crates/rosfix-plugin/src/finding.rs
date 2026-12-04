//! What a plugin reports: findings (with related locations and fixes) and rule metadata.

use crate::At;
use serde::{Deserialize, Serialize};

/// How serious a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Informational.
    Info,
    /// The default.
    Warning,
    /// Fails `rosfix` with the default `fail_on`.
    Error,
}

/// One finding to report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    path: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    column: Option<usize>,
    rule: String,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    severity: Option<Severity>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    help: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    related: Vec<Related>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    fix: Option<Fix>,
}

impl Finding {
    /// A finding on `path` (an input file, or a file the graph points at) for your
    /// `rule` id (`A-Z a-z 0-9 _ - .`, at most 64 characters).
    pub fn new(
        path: impl Into<String>,
        rule: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Finding {
            path: path.into(),
            line: None,
            column: None,
            rule: rule.into(),
            message: message.into(),
            severity: None,
            help: None,
            related: Vec::new(),
            fix: None,
        }
    }

    /// A finding at a location, such as `node.declared_at` or a result of
    /// [`File::find`](crate::File::find).
    pub fn on(at: &At, rule: impl Into<String>, message: impl Into<String>) -> Self {
        Finding::new(&at.path, rule, message).at(at.line, at.column)
    }

    /// 1-based line and column (column in characters).
    pub fn at(mut self, line: usize, column: usize) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self
    }

    /// A whole 1-based line.
    pub fn at_line(mut self, line: usize) -> Self {
        self.line = Some(line);
        self.column = None;
        self
    }

    /// Overrides the default severity (the rule's declared default, else warning).
    pub fn severity(mut self, s: Severity) -> Self {
        self.severity = Some(s);
        self
    }

    /// Text shown under the finding.
    pub fn help(mut self, h: impl Into<String>) -> Self {
        self.help = Some(h.into());
        self
    }

    /// Another location that explains the finding, such as the other end of a
    /// mismatched connection (at most 10 per finding).
    pub fn related(mut self, at: &At, message: impl Into<String>) -> Self {
        self.related.push(Related {
            path: at.path.clone(),
            line: Some(at.line),
            column: Some(at.column),
            message: message.into(),
        });
        self
    }

    /// A proposed fix. rosfix applies it with `--fix --write` only when the plugin's
    /// entry sets `allow_fixes = true` and re-analysis shows the finding gone with no new
    /// error; otherwise it is shown as a suggestion.
    pub fn fix(mut self, fix: Fix) -> Self {
        self.fix = Some(fix);
        self
    }

    /// The file the finding is on.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Its 1-based line, when set.
    pub fn line(&self) -> Option<usize> {
        self.line
    }

    /// Its 1-based column, when set.
    pub fn column(&self) -> Option<usize> {
        self.column
    }

    /// The rule id.
    pub fn rule(&self) -> &str {
        &self.rule
    }

    /// The message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The severity, when overridden.
    pub fn severity_override(&self) -> Option<Severity> {
        self.severity
    }

    /// The help text, when set.
    pub fn help_text(&self) -> Option<&str> {
        self.help.as_deref()
    }

    /// Related locations.
    pub fn related_locations(&self) -> &[Related] {
        &self.related
    }

    /// The proposed fix, when set.
    pub fn proposed_fix(&self) -> Option<&Fix> {
        self.fix.as_ref()
    }

    /// The identity rosfix uses to drop duplicates.
    pub(crate) fn key(&self) -> (&str, Option<usize>, Option<usize>, &str) {
        (&self.path, self.line, self.column, &self.rule)
    }
}

/// A location that explains a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Related {
    /// File path.
    pub path: String,
    /// 1-based line.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub line: Option<usize>,
    /// 1-based column, in characters.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub column: Option<usize>,
    /// What is at this location.
    pub message: String,
}

/// A fix: text edits, all in files the plugin was given, none overlapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fix {
    /// What the fix does, shown to the user.
    pub description: String,
    /// The edits.
    pub edits: Vec<Edit>,
}

/// Replace the text from (`line`, `column`) up to, not including,
/// (`end_line`, `end_column`) with `text`. Positions are 1-based, columns in characters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edit {
    /// File path.
    pub path: String,
    /// Start line.
    pub line: usize,
    /// Start column.
    pub column: usize,
    /// End line.
    pub end_line: usize,
    /// End column (exclusive).
    pub end_column: usize,
    /// Replacement text (empty deletes).
    pub text: String,
}

impl Fix {
    /// A fix with no edits yet.
    pub fn new(description: impl Into<String>) -> Self {
        Fix {
            description: description.into(),
            edits: Vec::new(),
        }
    }

    /// Replaces the text from `start` up to `end` (exclusive). Both must be in the same
    /// file; [`File::span`](crate::File::span) gives both ends of a byte range.
    ///
    /// # Panics
    /// When `start` and `end` are in different files.
    pub fn replace(mut self, start: &At, end: &At, text: impl Into<String>) -> Self {
        assert_eq!(start.path, end.path, "a fix edit must stay in one file");
        self.edits.push(Edit {
            path: start.path.clone(),
            line: start.line,
            column: start.column,
            end_line: end.line,
            end_column: end.column,
            text: text.into(),
        });
        self
    }

    /// Inserts `text` at `at`.
    pub fn insert(self, at: &At, text: impl Into<String>) -> Self {
        self.replace(at, at, text)
    }
}

/// Metadata for one of a plugin's rules, declared with [`Plugin::rule`](crate::Plugin::rule).
///
/// Once a plugin declares rules, rosfix rejects findings for any other rule id, uses
/// the declared severity when a finding sets none, and links `url` from the finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleInfo {
    /// The rule id findings use.
    pub id: String,
    /// One line describing what the rule checks.
    pub summary: String,
    /// Default severity for its findings.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub severity: Option<Severity>,
    /// Documentation (http or https).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub url: Option<String>,
}

impl RuleInfo {
    /// A rule with an id and a one-line summary.
    pub fn new(id: impl Into<String>, summary: impl Into<String>) -> Self {
        RuleInfo {
            id: id.into(),
            summary: summary.into(),
            severity: None,
            url: None,
        }
    }

    /// Default severity.
    pub fn severity(mut self, s: Severity) -> Self {
        self.severity = Some(s);
        self
    }

    /// Documentation link.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_and_fix_serialize_in_protocol_form() {
        let a = At::new("l.py", 2, 6);
        let b = At::new("l.py", 2, 20);
        let f = Finding::on(&a, "r", "m")
            .related(&At::new("p.xml", 3, 1), "declared here")
            .fix(Fix::new("use loopback").replace(&a, &b, "'127.0.0.1'"));
        assert_eq!(
            serde_json::to_string(&f).unwrap(),
            r#"{"path":"l.py","line":2,"column":6,"rule":"r","message":"m","related":[{"path":"p.xml","line":3,"column":1,"message":"declared here"}],"fix":{"description":"use loopback","edits":[{"path":"l.py","line":2,"column":6,"end_line":2,"end_column":20,"text":"'127.0.0.1'"}]}}"#
        );
        assert_eq!(f.related_locations().len(), 1);
        assert_eq!(f.proposed_fix().unwrap().edits.len(), 1);
        let insert = Fix::new("add").insert(&a, "x");
        assert_eq!(
            (insert.edits[0].end_line, insert.edits[0].end_column),
            (2, 6)
        );
    }

    #[test]
    #[should_panic(expected = "one file")]
    fn an_edit_cannot_span_files() {
        let _ = Fix::new("x").replace(&At::new("a", 1, 1), &At::new("b", 1, 1), "");
    }

    #[test]
    fn rule_info_omits_unset_fields() {
        let r = RuleInfo::new("no-ip", "Hard-coded address").severity(Severity::Error);
        assert_eq!(
            serde_json::to_string(&r).unwrap(),
            r#"{"id":"no-ip","summary":"Hard-coded address","severity":"error"}"#
        );
    }
}
