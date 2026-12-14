//! Long-running analysis on top of the incremental engine: `--watch` and `--lsp`.
//!
//! A [`Session`] keeps the parse cache and the previous run's snapshot, so every
//! re-analysis is a change event: only edited files are parsed again and only agents that
//! read those kinds of files run again (see `agents::run`).

use crate::config::Config;
use crate::diag::Diagnostic;
use crate::engine::{Analysis, Options, analyze, fingerprint};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

pub struct Session {
    root: PathBuf,
    config: Config,
    opts: Options,
    pub last: Analysis,
    /// Re-analysis time of the last update, in milliseconds.
    pub last_ms: u128,
}

/// Findings that appeared or disappeared with one update: (fingerprint, display line).
#[derive(Debug, Default)]
pub struct Delta {
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// A path in one spelling for comparisons (`/` separators, no `\\?\`, lower case on Windows).
fn norm_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

fn line(a: &Analysis, d: &Diagnostic) -> String {
    let f = a.index.file(d.loc.file);
    let (l, c) = f.line_col(d.loc.start);
    format!(
        "{}[{}] {}:{l}:{c}: {}",
        d.severity.as_str(),
        d.rule,
        f.rel_path,
        d.message
    )
}

fn keyed(a: &Analysis) -> BTreeMap<String, String> {
    a.diagnostics
        .iter()
        .map(|d| (fingerprint(&a.index, d), line(a, d)))
        .collect()
}

impl Session {
    pub fn new(root: &Path, config: Config, mut opts: Options) -> Self {
        opts.cache = Some(Default::default());
        let t = Instant::now();
        let last = analyze(root, &config, &opts);
        Session {
            root: root.to_path_buf(),
            config,
            opts,
            last,
            last_ms: t.elapsed().as_millis(),
        }
    }

    /// Re-analyses with in-memory file contents (unsaved editor buffers) and returns what changed.
    pub fn reanalyze(&mut self, overrides: HashMap<PathBuf, String>) -> Delta {
        // Editors and callers spell paths differently (`/` vs `\`, drive-letter case): use the
        // indexer's own path for each overridden file.
        let known: HashMap<String, PathBuf> = self
            .last
            .index
            .sources
            .files
            .iter()
            .map(|f| (norm_path(&f.abs_path), f.abs_path.clone()))
            .collect();
        let mut o = self.opts.clone();
        o.overrides = overrides
            .into_iter()
            .map(|(p, t)| (known.get(&norm_path(&p)).cloned().unwrap_or(p), t))
            .collect();
        o.previous = Some(Arc::new(self.last.snapshot()));
        let t = Instant::now();
        let next = analyze(&self.root, &self.config, &o);
        self.last_ms = t.elapsed().as_millis();
        let (before, after) = (keyed(&self.last), keyed(&next));
        let delta = Delta {
            added: after
                .iter()
                .filter(|(k, _)| !before.contains_key(*k))
                .map(|(_, v)| v.clone())
                .collect(),
            removed: before
                .iter()
                .filter(|(k, _)| !after.contains_key(*k))
                .map(|(_, v)| v.clone())
                .collect(),
        };
        self.last = next;
        delta
    }

    /// Starts over with a new configuration (after `rosfix.toml` changed): a fresh cache and
    /// a full analysis.
    pub fn reconfigure(&mut self, config: Config) {
        let opts = Options {
            overrides: HashMap::new(),
            previous: None,
            ..self.opts.clone()
        };
        *self = Session::new(&self.root, config, opts);
    }
}

/// Files whose changes the editor reports through `workspace/didChangeWatchedFiles`:
/// plugins and the configuration, which are rarely open in the editor.
const WATCHED: [&str; 3] = ["**/*.wasm", "**/*.py", "**/rosfix.toml"];

// ---------------------------------------------------------------------------- --watch

/// Modification times of every file the analysis looked at, plus the directory listing
/// (new or deleted files change the set).
fn stamps(root: &Path) -> BTreeMap<PathBuf, (SystemTime, u64)> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            !matches!(
                e.file_name().to_str(),
                Some(".git" | "build" | "install" | "log" | "target")
            )
        })
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            e.metadata().ok().map(|m| {
                (
                    e.path().to_path_buf(),
                    (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()),
                )
            })
        })
        .collect()
}

/// `rosfix --watch`: prints the findings once, then the findings that appear (`+`) or
/// disappear (`-`) whenever a file changes. Runs until interrupted.
pub fn watch(root: &Path, config: Config, opts: Options, interval_ms: u64) -> ! {
    let mut s = Session::new(root, config, opts);
    for d in &s.last.diagnostics {
        println!("  {}", line(&s.last, d));
    }
    eprintln!(
        "rosfix: watching {} — {} finding(s), analysed in {} ms",
        root.display(),
        s.last.diagnostics.len(),
        s.last_ms
    );
    let mut seen = stamps(root);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(interval_ms));
        let now = stamps(root);
        if now == seen {
            continue;
        }
        seen = now;
        let d = s.reanalyze(HashMap::new());
        for l in &d.removed {
            println!("- {l}");
        }
        for l in &d.added {
            println!("+ {l}");
        }
        let reused = s.last.runs.iter().filter(|r| r.reused).count();
        eprintln!(
            "rosfix: {} new, {} fixed, {} total — re-analysed in {} ms ({} file(s) parsed, {} agent(s) reused)",
            d.added.len(),
            d.removed.len(),
            s.last.diagnostics.len(),
            s.last_ms,
            s.last.stats().files_parsed,
            reused
        );
    }
}

// ---------------------------------------------------------------------------- --lsp

fn read_message(input: &mut impl std::io::BufRead) -> Option<serde_json::Value> {
    let mut len = None;
    loop {
        let mut h = String::new();
        if input.read_line(&mut h).ok()? == 0 {
            return None;
        }
        let h = h.trim();
        if h.is_empty() {
            break;
        }
        if let Some(v) = h.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    std::io::Read::read_exact(input, &mut buf).ok()?;
    serde_json::from_slice(&buf).ok()
}

fn write_message(out: &mut impl std::io::Write, v: &serde_json::Value) {
    let body = v.to_string();
    let _ = write!(out, "Content-Length: {}\r\n\r\n{body}", body.len());
    let _ = out.flush();
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    let p = uri.strip_prefix("file://")?;
    let p = percent_decode(p);
    // file:///d:/x on Windows
    let p = if p.len() > 2 && p.as_bytes()[0] == b'/' && p.as_bytes()[2] == b':' {
        p[1..].to_string()
    } else {
        p
    };
    Some(PathBuf::from(p))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn path_to_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

/// LSP diagnostics for every file with findings, plus empty lists for files that had some
/// before (so editors clear them).
/// The LSP range (0-based lines and characters) of a byte span in a loaded file.
fn lsp_range(
    a: &Analysis,
    file: crate::source::FileId,
    start: usize,
    end: usize,
) -> serde_json::Value {
    let f = a.index.file(file);
    let (l0, c0) = f.line_col(start);
    let (l1, c1) = f.line_col(end.max(start));
    serde_json::json!({"start": {"line": l0.saturating_sub(1), "character": c0.saturating_sub(1)}, "end": {"line": l1.saturating_sub(1), "character": c1.saturating_sub(1)}})
}

/// A finding as an LSP diagnostic.
fn lsp_diagnostic(a: &Analysis, d: &Diagnostic) -> serde_json::Value {
    let severity = match d.severity {
        crate::rules::Severity::Error => 1,
        crate::rules::Severity::Warning => 2,
        crate::rules::Severity::Info => 3,
    };
    let mut msg = d.message.clone();
    if let Some(h) = &d.help {
        msg.push('\n');
        msg.push_str(h);
    }
    serde_json::json!({
        "range": lsp_range(a, d.loc.file, d.loc.start, d.loc.end),
        "severity": severity,
        "code": d.rule,
        "source": "rosfix",
        "message": msg,
    })
}

/// Quick fixes for the findings in `uri` whose lines overlap `range`: one code action per
/// fix, its edits as a workspace edit. Safe fixes are marked preferred.
fn code_actions(a: &Analysis, uri: &str, range: &serde_json::Value) -> Vec<serde_json::Value> {
    let Some(path) = uri_to_path(uri) else {
        return Vec::new();
    };
    let want = norm_path(&path);
    let line = |p: &serde_json::Value| p["line"].as_u64().unwrap_or(0);
    let (from, to) = (line(&range["start"]), line(&range["end"]));
    let mut actions = Vec::new();
    for d in &a.diagnostics {
        let Some(fix) = &d.fix else { continue };
        let f = a.index.file(d.loc.file);
        if f.abs_path.as_os_str().is_empty() || norm_path(&f.abs_path) != want {
            continue;
        }
        let diag = lsp_diagnostic(a, d);
        if line(&diag["range"]["end"]) < from || line(&diag["range"]["start"]) > to {
            continue;
        }
        let mut changes: BTreeMap<String, Vec<serde_json::Value>> = BTreeMap::new();
        for e in &fix.edits {
            let ef = a.index.file(e.file);
            changes
                .entry(path_to_uri(&ef.abs_path))
                .or_default()
                .push(serde_json::json!({"range": lsp_range(a, e.file, e.start, e.end), "newText": e.replacement}));
        }
        actions.push(serde_json::json!({
            "title": format!("{} ({})", fix.description, d.rule),
            "kind": "quickfix",
            "diagnostics": [diag],
            "isPreferred": fix.safety == crate::diag::FixSafety::Safe,
            "edit": {"changes": changes},
        }));
    }
    actions
}

fn lsp_location(a: &Analysis, l: crate::source::Loc) -> serde_json::Value {
    serde_json::json!({
        "uri": path_to_uri(&a.index.file(l.file).abs_path),
        "range": lsp_range(a, l.file, l.start, l.end),
    })
}

/// The workspace file an LSP `textDocument` names.
fn doc_file(a: &Analysis, root: &Path, p: &serde_json::Value) -> Option<crate::source::FileId> {
    let path = p["textDocument"]["uri"].as_str().and_then(uri_to_path)?;
    let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    a.index.find_rel(&rel)
}

/// Launch argument values inline (see `lsp_nav::launch_arg_hints`).
fn inlay_hints(a: &Analysis, root: &Path, p: &serde_json::Value) -> serde_json::Value {
    let Some(fid) = doc_file(a, root, p) else {
        return serde_json::Value::Null;
    };
    let line = |k: &str| p["range"][k]["line"].as_u64().map(|l| l as usize);
    let (from, to) = (
        line("start").unwrap_or(0),
        line("end").unwrap_or(usize::MAX),
    );
    let f = a.index.file(fid);
    let hints: Vec<serde_json::Value> = crate::lsp_nav::launch_arg_hints(a, fid)
        .into_iter()
        .filter_map(|(byte, label)| {
            let (l, c) = f.line_col(byte);
            let (l, c) = (l.saturating_sub(1), c.saturating_sub(1));
            (from..=to).contains(&l).then(|| {
                serde_json::json!({"position": {"line": l, "character": c}, "label": label, "paddingLeft": true})
            })
        })
        .collect();
    serde_json::Value::Array(hints)
}

/// Hover, definition and references at a text position (see `lsp_nav`).
fn navigate(a: &Analysis, root: &Path, method: &str, p: &serde_json::Value) -> serde_json::Value {
    use crate::lsp_nav;
    let null = serde_json::Value::Null;
    let Some(path) = p["textDocument"]["uri"].as_str().and_then(uri_to_path) else {
        return null;
    };
    let rel = path
        .strip_prefix(root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/");
    let Some(fid) = a.index.find_rel(&rel) else {
        return null;
    };
    let pos = &p["position"];
    let (line, ch) = (
        pos["line"].as_u64().unwrap_or(0) as usize,
        pos["character"].as_u64().unwrap_or(0) as usize,
    );
    let Some(byte) = lsp_nav::offset(&a.index.file(fid).text, line, ch) else {
        return null;
    };
    let occ = lsp_nav::occurrences(a);
    let Some(sym) = lsp_nav::at(&occ, fid, byte).into_iter().next() else {
        return null;
    };
    let locations = |v: Vec<crate::source::Loc>| {
        serde_json::Value::Array(v.into_iter().map(|l| lsp_location(a, l)).collect())
    };
    match method {
        "textDocument/hover" => serde_json::json!({
            "contents": {"kind": "markdown", "value": lsp_nav::hover(a, &occ, &sym)}
        }),
        "textDocument/definition" => locations(lsp_nav::definition(&occ, &sym)),
        _ => {
            let decl = p["context"]["includeDeclaration"].as_bool().unwrap_or(true);
            locations(lsp_nav::references(&occ, &sym, decl))
        }
    }
}

/// The loaded file at `uri`, if the analysis has it.
fn file_at(a: &Analysis, uri: &str) -> Option<crate::source::FileId> {
    let want = norm_path(&uri_to_path(uri)?);
    (0..a.index.sources.files.len()).find(|&id| {
        let f = a.index.file(id);
        !f.abs_path.as_os_str().is_empty() && norm_path(&f.abs_path) == want
    })
}

/// Markdown for the findings under `position` in `uri`: the rule, what it means, and links.
/// A plugin finding (W001) shows the plugin's own rule and the link it declared.
fn hover(a: &Analysis, uri: &str, position: &serde_json::Value) -> Option<serde_json::Value> {
    let file = file_at(a, uri)?;
    let line = position["line"].as_u64()? as usize + 1;
    let col = position["character"].as_u64()? as usize + 1;
    let f = a.index.file(file);
    let mut parts = Vec::new();
    for d in a.diagnostics.iter().filter(|d| d.loc.file == file) {
        let start = f.line_col(d.loc.start);
        let end = f.line_col(d.loc.end.max(d.loc.start));
        // An empty span covers its whole line.
        let inside = if start == end {
            line == start.0
        } else {
            (line, col) >= start && (line, col) <= end
        };
        if !inside {
            continue;
        }
        let mut md = match crate::agents::plugins::origin(d) {
            Some((plugin, rule)) => format!(
                "**{plugin}/{rule}** (W001, from plugin `{plugin}`)\n\n{}",
                d.message
            ),
            None => match crate::rules::find(d.rule) {
                Some(r) => format!(
                    "**{}** {}: {}\n\n{}\n\n{}",
                    r.id, r.name, r.summary, d.message, r.explanation
                ),
                None => format!("**{}**\n\n{}", d.rule, d.message),
            },
        };
        if let Some(h) = &d.help {
            md += &format!("\n\n{h}");
        }
        for (title, url) in &d.references {
            md += &format!("\n\n[{title}]({url})");
        }
        if let Some((plugin, rule)) = crate::agents::plugins::origin(d) {
            md += &format!("\n\n`rosfix plugin list --explain {plugin}/{rule}`");
        }
        parts.push(md);
    }
    if parts.is_empty() {
        return None;
    }
    Some(serde_json::json!({"contents": {"kind": "markdown", "value": parts.join("\n\n---\n\n")}}))
}

/// One lens per `[[plugins]]` entry in rosfix.toml, on its `path = "…"`: how many findings
/// it reported in the last analysis, or why it failed.
fn code_lenses(a: &Analysis, config: &Config, uri: &str) -> Vec<serde_json::Value> {
    let Some(file) = a.index.plugin_config_file(config) else {
        return Vec::new();
    };
    if file_at(a, uri) != Some(file) {
        return Vec::new();
    }
    let text = &a.index.file(file).text;
    let mut lenses = Vec::new();
    for spec in &config.plugins {
        let Some(at) = text.find(&format!("\"{}\"", spec.path)) else {
            continue;
        };
        let failed = format!("plugin `{}`: ", spec.name);
        let failure = a
            .diagnostics
            .iter()
            .find(|d| d.rule == "W002" && d.message.starts_with(&failed));
        let findings = a
            .diagnostics
            .iter()
            .filter(|d| crate::agents::plugins::origin(d).is_some_and(|(p, _)| p == spec.name))
            .count();
        let mut title = match failure {
            Some(d) => format!("{}: {}", spec.name, &d.message[failed.len()..]),
            None => format!("{}: {findings} finding(s)", spec.name),
        };
        if spec.sha256.is_none() {
            title += " · not pinned";
        }
        lenses.push(serde_json::json!({
            "range": lsp_range(a, file, at, at + spec.path.len() + 2),
            "command": {"title": title, "command": ""},
        }));
    }
    lenses
}

fn publish(s: &Session, previously: &mut Vec<String>, out: &mut impl std::io::Write) {
    let a = &s.last;
    let mut by_file: BTreeMap<String, Vec<serde_json::Value>> = BTreeMap::new();
    for d in &a.diagnostics {
        let f = a.index.file(d.loc.file);
        if f.abs_path.as_os_str().is_empty() {
            continue; // knowledge-pack pseudo files
        }
        by_file
            .entry(path_to_uri(&f.abs_path))
            .or_default()
            .push(lsp_diagnostic(a, d));
    }
    for uri in previously.iter() {
        by_file.entry(uri.clone()).or_default();
    }
    for (uri, diags) in &by_file {
        write_message(
            out,
            &serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": diags}}),
        );
    }
    *previously = by_file
        .into_iter()
        .filter(|(_, d)| !d.is_empty())
        .map(|(u, _)| u)
        .collect();
}

/// `rosfix --lsp`: a minimal language server over stdio. Diagnostics are published for the
/// whole workspace after `initialized`, and again after every change to an open document
/// (unsaved contents are analysed as in-memory overrides) or save.
pub fn lsp(
    root: &Path,
    config: Config,
    opts: Options,
    input: &mut impl std::io::BufRead,
    out: &mut impl std::io::Write,
) {
    let mut session: Option<Session> = None;
    let mut open: HashMap<PathBuf, String> = HashMap::new();
    let mut published = Vec::new();
    let (mut config, mut opts) = (Some(config), Some(opts));
    let mut can_watch = false;
    while let Some(msg) = read_message(input) {
        let method = msg["method"].as_str().unwrap_or_default();
        let id = msg.get("id").cloned();
        match method {
            "initialize" => {
                can_watch = msg["params"]["capabilities"]["workspace"]["didChangeWatchedFiles"]
                    ["dynamicRegistration"]
                    .as_bool()
                    .unwrap_or(false);
                write_message(
                    out,
                    &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": {
                        "capabilities": {
                            "textDocumentSync": {"openClose": true, "change": 1, "save": {"includeText": false}},
                            "codeActionProvider": {"codeActionKinds": ["quickfix"]},
                            "hoverProvider": true,
                            "definitionProvider": true,
                            "referencesProvider": true,
                            "inlayHintProvider": true,
                            "codeLensProvider": {"resolveProvider": false}
                        },
                        "serverInfo": {"name": "rosfix", "version": env!("CARGO_PKG_VERSION")}
                    }}),
                )
            }
            "initialized" => {
                if can_watch {
                    let watchers: Vec<_> = WATCHED
                        .iter()
                        .map(|g| serde_json::json!({"globPattern": g}))
                        .collect();
                    write_message(
                        out,
                        &serde_json::json!({"jsonrpc": "2.0", "id": "rosfix-watch",
                        "method": "client/registerCapability",
                        "params": {"registrations": [{
                            "id": "rosfix-watch",
                            "method": "workspace/didChangeWatchedFiles",
                            "registerOptions": {"watchers": watchers}
                        }]}}),
                    );
                }
                if let (Some(c), Some(o)) = (config.take(), opts.take()) {
                    let s = Session::new(root, c, o);
                    publish(&s, &mut published, out);
                    session = Some(s);
                }
            }
            "workspace/didChangeWatchedFiles" => {
                let Some(s) = session.as_mut() else { continue };
                let changes = msg["params"]["changes"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let config_changed = changes.iter().any(|c| {
                    c["uri"]
                        .as_str()
                        .and_then(uri_to_path)
                        .is_some_and(|p| p.file_name().is_some_and(|n| n == "rosfix.toml"))
                });
                if config_changed {
                    match Config::load_from_dir(root) {
                        Ok(c) => {
                            s.reconfigure(c);
                            if !open.is_empty() {
                                s.reanalyze(open.clone());
                            }
                        }
                        Err(e) => {
                            // Keep the last good configuration and say why.
                            write_message(
                                out,
                                &serde_json::json!({"jsonrpc": "2.0", "method": "window/showMessage",
                                    "params": {"type": 1, "message": format!("rosfix: {e}")}}),
                            );
                            continue;
                        }
                    }
                } else {
                    s.reanalyze(open.clone());
                }
                publish(s, &mut published, out);
            }
            "textDocument/didOpen"
            | "textDocument/didChange"
            | "textDocument/didSave"
            | "textDocument/didClose" => {
                let p = &msg["params"];
                let Some(path) = p["textDocument"]["uri"].as_str().and_then(uri_to_path) else {
                    continue;
                };
                match method {
                    "textDocument/didOpen" => {
                        if let Some(t) = p["textDocument"]["text"].as_str() {
                            open.insert(path, t.to_string());
                        }
                    }
                    "textDocument/didChange" => {
                        if let Some(t) = p["contentChanges"]
                            .as_array()
                            .and_then(|c| c.last())
                            .and_then(|c| c["text"].as_str())
                        {
                            open.insert(path, t.to_string());
                        }
                    }
                    "textDocument/didClose" => {
                        open.remove(&path);
                    }
                    _ => {}
                }
                if let Some(s) = session.as_mut() {
                    s.reanalyze(open.clone());
                    publish(s, &mut published, out);
                }
            }
            "textDocument/codeAction" => {
                let p = &msg["params"];
                let actions = match (&session, p["textDocument"]["uri"].as_str()) {
                    (Some(s), Some(uri)) => code_actions(&s.last, uri, &p["range"]),
                    _ => Vec::new(),
                };
                write_message(
                    out,
                    &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": actions}),
                );
            }
            "textDocument/inlayHint" => {
                let result = session.as_ref().map_or(serde_json::Value::Null, |s| {
                    inlay_hints(&s.last, root, &msg["params"])
                });
                write_message(
                    out,
                    &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}),
                );
            }
            "textDocument/hover" => {
                // The findings under the cursor, then what the symbol there is.
                let p = &msg["params"];
                let result = session.as_ref().map_or(serde_json::Value::Null, |s| {
                    let findings = p["textDocument"]["uri"]
                        .as_str()
                        .and_then(|uri| hover(&s.last, uri, &p["position"]));
                    let symbol = navigate(&s.last, root, method, p);
                    let text =
                        |v: &serde_json::Value| v["contents"]["value"].as_str().map(str::to_string);
                    let parts: Vec<String> = findings
                        .iter()
                        .chain(std::iter::once(&symbol))
                        .filter_map(text)
                        .collect();
                    if parts.is_empty() {
                        serde_json::Value::Null
                    } else {
                        serde_json::json!({"contents": {"kind": "markdown", "value": parts.join("\n\n---\n\n")}})
                    }
                });
                write_message(
                    out,
                    &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}),
                );
            }
            "textDocument/definition" | "textDocument/references" => {
                let result = session.as_ref().map_or(serde_json::Value::Null, |s| {
                    navigate(&s.last, root, method, &msg["params"])
                });
                write_message(
                    out,
                    &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}),
                );
            }
            "textDocument/codeLens" => {
                let lenses = match (&session, msg["params"]["textDocument"]["uri"].as_str()) {
                    (Some(s), Some(uri)) => code_lenses(&s.last, &s.config, uri),
                    _ => Vec::new(),
                };
                write_message(
                    out,
                    &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": lenses}),
                );
            }
            "shutdown" => write_message(
                out,
                &serde_json::json!({"jsonrpc": "2.0", "id": id, "result": null}),
            ),
            "exit" => return,
            _ => {
                // Unknown requests get an empty result; notifications are ignored.
                if id.is_some() && !method.is_empty() {
                    write_message(
                        out,
                        &serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": "method not found"}}),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A parameter file whose second section misspells `ros__parameters` (P002). The first
    /// section keeps it recognisable as a parameter file.
    const BAD: &str = "m:\n  ros__parameters:\n    y: 1\nn:\n  ros__parametres:\n    x: 1\n";

    fn ws() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let w = |r: &str, t: &str| {
            let p = d.path().join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(
            "p/package.xml",
            "<package format=\"3\"><name>p</name></package>",
        );
        w(
            "p/config/a.yaml",
            BAD.replace("parametres", "parameters").as_str(),
        );
        d
    }

    #[test]
    fn session_reports_new_and_fixed_findings() {
        let d = ws();
        let mut s = Session::new(d.path(), Config::default(), Options::default());
        assert!(s.last.diagnostics.iter().all(|x| x.rule != "P002"));
        let yaml = d.path().join("p/config/a.yaml");
        let bad = HashMap::from([(yaml.clone(), BAD.to_string())]);
        let delta = s.reanalyze(bad);
        assert!(
            delta.added.iter().any(|l| l.contains("[P002]")),
            "{delta:?}"
        );
        assert!(
            s.last.stats().files_reused > 0,
            "unchanged files must come from the cache"
        );
        let delta = s.reanalyze(HashMap::new());
        assert!(
            delta.removed.iter().any(|l| l.contains("[P002]")),
            "{delta:?}"
        );
    }

    #[test]
    fn lsp_publishes_diagnostics_for_unsaved_changes() {
        let d = ws();
        let yaml = d.path().join("p/config/a.yaml");
        let uri = path_to_uri(&yaml);
        let msgs = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "text": BAD}}}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "shutdown"}),
            serde_json::json!({"jsonrpc": "2.0", "method": "exit"}),
        ];
        let mut input = Vec::new();
        for m in &msgs {
            let b = m.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes());
        }
        let mut out = Vec::new();
        lsp(
            d.path(),
            Config::default(),
            Options::default(),
            &mut std::io::Cursor::new(input),
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("\"capabilities\""), "{text}");
        assert!(
            text.contains("publishDiagnostics") && text.contains("P002"),
            "{text}"
        );
        assert!(
            text.contains(&uri) || text.to_lowercase().contains(&uri.to_lowercase()),
            "{text}"
        );
    }

    #[test]
    fn lsp_hover_definition_and_references() {
        let d = tempfile::tempdir().unwrap();
        let w = |r: &str, t: &str| {
            let p = d.path().join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(
            "demo/package.xml",
            "<package format=\"3\"><name>demo</name><depend>rclcpp</depend><depend>std_msgs</depend></package>",
        );
        w(
            "demo/CMakeLists.txt",
            "project(demo)\nadd_executable(talker src/talker.cpp)\nadd_executable(listener src/listener.cpp)\ninstall(TARGETS talker listener DESTINATION lib/${PROJECT_NAME})\nament_package()\n",
        );
        let talker = "#include <rclcpp/rclcpp.hpp>\n#include <std_msgs/msg/string.hpp>\nclass Talker : public rclcpp::Node {\npublic:\n  Talker() : Node(\"talker\") {\n    declare_parameter(\"rate\", 1.0);\n    pub_ = create_publisher<std_msgs::msg::String>(\"chatter\", 10);\n  }\n  rclcpp::Publisher<std_msgs::msg::String>::SharedPtr pub_;\n};\n";
        let listener = "#include <rclcpp/rclcpp.hpp>\n#include <std_msgs/msg/string.hpp>\nclass Listener : public rclcpp::Node {\npublic:\n  Listener() : Node(\"listener\") {\n    sub_ = create_subscription<std_msgs::msg::String>(\"chatter\", 10, [](std_msgs::msg::String::SharedPtr) {});\n  }\n  rclcpp::Subscription<std_msgs::msg::String>::SharedPtr sub_;\n};\n";
        w("demo/src/talker.cpp", talker);
        w("demo/src/listener.cpp", listener);
        w(
            "demo/config/talker.yaml",
            "talker:\n  ros__parameters:\n    rate: 2.0\n",
        );
        w(
            "demo/launch/demo.launch.xml",
            "<launch>\n  <node pkg=\"demo\" exec=\"talker\">\n    <param from=\"$(find-pkg-share demo)/config/talker.yaml\"/>\n  </node>\n  <node pkg=\"demo\" exec=\"listener\"/>\n</launch>\n",
        );
        let uri = |r: &str| path_to_uri(&d.path().join(r));
        // Line and character of the first occurrence of `needle` in `text`.
        let pos = |text: &str, needle: &str| {
            let i = text.find(needle).unwrap();
            let line = text[..i].matches('\n').count();
            let ch = i - text[..i].rfind('\n').map_or(0, |n| n + 1);
            serde_json::json!({"line": line, "character": ch + 1})
        };
        let yaml = "talker:\n  ros__parameters:\n    rate: 2.0\n";
        let req = |id: u64, m: &str, file: &str, p: serde_json::Value| serde_json::json!({"jsonrpc": "2.0", "id": id, "method": m, "params": {"textDocument": {"uri": uri(file)}, "position": p, "context": {"includeDeclaration": true}}});
        let msgs = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            req(
                2,
                "textDocument/hover",
                "demo/config/talker.yaml",
                pos(yaml, "rate"),
            ),
            req(
                3,
                "textDocument/definition",
                "demo/config/talker.yaml",
                pos(yaml, "rate"),
            ),
            req(
                4,
                "textDocument/references",
                "demo/src/listener.cpp",
                pos(listener, "\"chatter\""),
            ),
            req(
                5,
                "textDocument/definition",
                "demo/src/listener.cpp",
                pos(listener, "\"chatter\""),
            ),
            req(
                6,
                "textDocument/hover",
                "demo/config/talker.yaml",
                pos(yaml, "talker"),
            ),
            serde_json::json!({"jsonrpc": "2.0", "method": "exit"}),
        ];
        let mut input = Vec::new();
        for m in &msgs {
            let b = m.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes());
        }
        let mut out = Vec::new();
        lsp(
            d.path(),
            Config::default(),
            Options::default(),
            &mut std::io::Cursor::new(input),
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        let mut replies = std::collections::HashMap::new();
        for part in text.split("Content-Length:").skip(1) {
            let body = &part[part.find('{').unwrap()..];
            let v: serde_json::Value = serde_json::from_str(body).unwrap();
            if let Some(id) = v["id"].as_u64() {
                replies.insert(id, v["result"].clone());
            }
        }
        let caps = &replies[&1]["capabilities"];
        assert_eq!(caps["hoverProvider"], true);
        let hover = replies[&2]["contents"]["value"]
            .as_str()
            .unwrap_or_default();
        assert!(
            hover.contains("rate") && hover.contains("talker.cpp"),
            "{hover}"
        );
        let def = &replies[&3][0];
        assert!(
            def["uri"].as_str().unwrap().ends_with("talker.cpp"),
            "{def}"
        );
        assert_eq!(def["range"]["start"]["line"], 5);
        let files: Vec<String> = replies[&4]
            .as_array()
            .unwrap_or_else(|| panic!("{text}"))
            .iter()
            .map(|l| {
                l["uri"]
                    .as_str()
                    .unwrap()
                    .rsplit('/')
                    .next()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert!(
            files.contains(&"talker.cpp".to_string())
                && files.contains(&"listener.cpp".to_string()),
            "{files:?}"
        );
        let pubs = replies[&5].as_array().unwrap();
        assert_eq!(pubs.len(), 1);
        assert!(pubs[0]["uri"].as_str().unwrap().ends_with("talker.cpp"));
        // Not on a parameter or topic: no hover.
        assert!(replies[&6].is_null(), "{}", replies[&6]);
    }

    #[test]
    fn lsp_shows_launch_argument_values_inline() {
        let d = tempfile::tempdir().unwrap();
        let w = |r: &str, t: &str| {
            let p = d.path().join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(
            "demo/package.xml",
            "<package format=\"3\"><name>demo</name></package>",
        );
        let py = "from launch import LaunchDescription\nfrom launch.actions import DeclareLaunchArgument\nfrom launch.substitutions import LaunchConfiguration\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        DeclareLaunchArgument('robot', default_value='r1'),\n        Node(package='demo', executable='talker', namespace=LaunchConfiguration('robot')),\n    ])\n";
        w("demo/launch/a.launch.py", py);
        w(
            "demo/launch/b.launch.xml",
            "<launch>\n  <arg name=\"rate\" default=\"10\"/>\n  <node pkg=\"demo\" exec=\"talker\">\n    <param name=\"rate\" value=\"$(var rate)\"/>\n  </node>\n</launch>\n",
        );
        let req = |id: u64, file: &str| serde_json::json!({"jsonrpc": "2.0", "id": id, "method": "textDocument/inlayHint", "params": {"textDocument": {"uri": path_to_uri(&d.path().join(file))}, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 99, "character": 0}}}});
        let msgs = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            req(2, "demo/launch/a.launch.py"),
            req(3, "demo/launch/b.launch.xml"),
            serde_json::json!({"jsonrpc": "2.0", "method": "exit"}),
        ];
        let mut input = Vec::new();
        for m in &msgs {
            let b = m.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes());
        }
        let mut out = Vec::new();
        lsp(
            d.path(),
            Config::default(),
            Options::default(),
            &mut std::io::Cursor::new(input),
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        let mut replies = std::collections::HashMap::new();
        for part in text.split("Content-Length:").skip(1) {
            let v: serde_json::Value =
                serde_json::from_str(&part[part.find('{').unwrap()..]).unwrap();
            if let Some(id) = v["id"].as_u64() {
                replies.insert(id, v["result"].clone());
            }
        }
        let py_hints = replies[&2].as_array().unwrap_or_else(|| panic!("{text}"));
        assert_eq!(py_hints.len(), 1, "{text}");
        assert_eq!(py_hints[0]["label"], "= r1");
        // Right after `LaunchConfiguration('robot')` on line 7.
        assert_eq!(py_hints[0]["position"]["line"], 7);
        let line7 = py.lines().nth(7).unwrap();
        let end = line7.find("('robot')").unwrap() + "('robot')".len();
        assert_eq!(py_hints[0]["position"]["character"], end);
        let xml_hints = replies[&3].as_array().unwrap();
        assert_eq!(xml_hints.len(), 1, "{text}");
        assert_eq!(xml_hints[0]["label"], "= 10");
        assert_eq!(xml_hints[0]["position"]["line"], 3);
    }

    #[test]
    fn lsp_offers_fixes_as_code_actions() {
        let d = ws();
        let uri = path_to_uri(&d.path().join("p/config/a.yaml"));
        let range = serde_json::json!({"start": {"line": 0, "character": 0}, "end": {"line": 9, "character": 0}});
        let msgs = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "text": BAD}}}),
            serde_json::json!({"jsonrpc": "2.0", "id": 7, "method": "textDocument/codeAction", "params": {"textDocument": {"uri": uri}, "range": range, "context": {"diagnostics": []}}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "exit"}),
        ];
        let mut input = Vec::new();
        for m in &msgs {
            let b = m.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes());
        }
        let mut out = Vec::new();
        lsp(
            d.path(),
            Config::default(),
            Options::default(),
            &mut std::io::Cursor::new(input),
            &mut out,
        );
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("codeActionProvider"), "{text}");
        // The response to request 7 carries the P002 rename as a preferred quick fix.
        let reply = text
            .split("Content-Length")
            .find(|m| m.contains("\"id\":7"))
            .expect("code action reply");
        let body: serde_json::Value =
            serde_json::from_str(&reply[reply.find('{').unwrap()..]).unwrap();
        let action = body["result"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["title"].as_str().unwrap().contains("P002"))
            .unwrap_or_else(|| panic!("{body}"));
        assert_eq!(action["kind"], "quickfix");
        assert_eq!(action["isPreferred"], true);
        let edits = action["edit"]["changes"]
            .as_object()
            .unwrap()
            .values()
            .next()
            .unwrap();
        assert_eq!(edits[0]["newText"], "ros__parameters");
    }

    #[test]
    fn lsp_watches_plugins_and_reloads_the_config() {
        let d = ws();
        let yaml = d.path().join("p/config/a.yaml");
        let uri = path_to_uri(&yaml);
        // Read only when the editor reports the change: the session starts with defaults.
        std::fs::write(
            d.path().join("rosfix.toml"),
            "[rules]
P002 = \"off\"
",
        )
        .unwrap();
        let toml_uri = path_to_uri(&d.path().join("rosfix.toml"));
        let caps = serde_json::json!({"workspace": {"didChangeWatchedFiles": {"dynamicRegistration": true}}});
        let msgs = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"capabilities": caps}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "text": BAD}}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "workspace/didChangeWatchedFiles", "params": {"changes": [{"uri": toml_uri, "type": 2}]}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "exit"}),
        ];
        let mut input = Vec::new();
        for m in &msgs {
            let b = m.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes());
        }
        let mut out = Vec::new();
        lsp(
            d.path(),
            Config::default(),
            Options::default(),
            &mut std::io::Cursor::new(input),
            &mut out,
        );
        let mut cursor = std::io::Cursor::new(out);
        let mut sent = Vec::new();
        while let Some(m) = read_message(&mut cursor) {
            sent.push(m);
        }
        let register = sent
            .iter()
            .find(|m| m["method"] == "client/registerCapability")
            .expect("watchers registered");
        let globs =
            register["params"]["registrations"][0]["registerOptions"]["watchers"].to_string();
        assert!(
            globs.contains("**/*.wasm") && globs.contains("**/rosfix.toml"),
            "{globs}"
        );
        let for_yaml: Vec<&serde_json::Value> = sent
            .iter()
            .filter(|m| m["method"] == "textDocument/publishDiagnostics")
            .filter(|m| {
                m["params"]["uri"]
                    .as_str()
                    .unwrap_or_default()
                    .to_lowercase()
                    == uri.to_lowercase()
            })
            .collect();
        let codes = |m: &serde_json::Value| m["params"]["diagnostics"].to_string();
        assert!(
            for_yaml.iter().any(|m| codes(m).contains("P002")),
            "{sent:#?}"
        );
        // After the reload P002 is off; the unsaved buffer is still analysed.
        let last = for_yaml.last().unwrap();
        assert!(!codes(last).contains("P002"), "{last:#}");
    }

    /// Runs the server on `msgs` (after initialize/initialized) and returns what it sent.
    fn exchange(dir: &Path, config: Config, msgs: &[serde_json::Value]) -> Vec<serde_json::Value> {
        let mut input = Vec::new();
        let start = [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "initialized", "params": {}}),
        ];
        for m in start.iter().chain(msgs) {
            let b = m.to_string();
            input.extend(format!("Content-Length: {}\r\n\r\n{b}", b.len()).into_bytes());
        }
        let mut out = Vec::new();
        lsp(
            dir,
            config,
            Options::default(),
            &mut std::io::Cursor::new(input),
            &mut out,
        );
        let mut cursor = std::io::Cursor::new(out);
        std::iter::from_fn(|| read_message(&mut cursor)).collect()
    }

    fn reply(sent: &[serde_json::Value], id: u64) -> &serde_json::Value {
        &sent
            .iter()
            .find(|m| m["id"] == id)
            .unwrap_or_else(|| panic!("no reply {id}: {sent:#?}"))["result"]
    }

    #[test]
    fn lsp_hover_explains_the_finding_under_the_cursor() {
        let d = ws();
        let uri = path_to_uri(&d.path().join("p/config/a.yaml"));
        let at = |line, character| serde_json::json!({"textDocument": {"uri": uri}, "position": {"line": line, "character": character}});
        let sent = exchange(
            d.path(),
            Config::default(),
            &[
                serde_json::json!({"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {"textDocument": {"uri": uri, "text": BAD}}}),
                serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "textDocument/hover", "params": at(4, 4)}),
                serde_json::json!({"jsonrpc": "2.0", "id": 6, "method": "textDocument/hover", "params": at(0, 0)}),
            ],
        );
        assert!(sent[0]["result"]["capabilities"]["hoverProvider"] == true);
        let md = reply(&sent, 5)["contents"]["value"]
            .as_str()
            .unwrap_or_default();
        let rule = crate::rules::find("P002").unwrap();
        assert!(
            md.starts_with("**P002**") && md.contains(rule.summary),
            "{md}"
        );
        assert!(reply(&sent, 6).is_null());
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn lsp_code_lenses_show_each_plugins_last_run() {
        let d = ws();
        let out = r#"{"findings":[]}"#;
        let escaped: String = out.bytes().map(|b| format!("\\{b:02x}")).collect();
        let ok = format!(
            r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $w (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 1024) "{escaped}")
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 1024))
    (i32.store (i32.const 4) (i32.const {}))
    (drop (call $w (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))))"#,
            out.len()
        );
        std::fs::create_dir_all(d.path().join("tools")).unwrap();
        std::fs::write(d.path().join("tools/ok.wat"), ok).unwrap();
        std::fs::write(
            d.path().join("tools/bad.wat"),
            "(module (func (export \"_start\") unreachable))",
        )
        .unwrap();
        std::fs::write(
            d.path().join("rosfix.toml"),
            "[[plugins]]\npath = \"tools/ok.wat\"\n\n[[plugins]]\npath = \"tools/bad.wat\"\n",
        )
        .unwrap();
        let config = Config::load_from_dir(d.path()).unwrap();
        let uri = path_to_uri(&d.path().join("rosfix.toml"));
        let sent = exchange(
            d.path(),
            config,
            &[
                serde_json::json!({"jsonrpc": "2.0", "id": 5, "method": "textDocument/codeLens", "params": {"textDocument": {"uri": uri}}}),
            ],
        );
        let lenses = reply(&sent, 5).as_array().cloned().unwrap_or_default();
        let titles: Vec<&str> = lenses
            .iter()
            .map(|l| l["command"]["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles.len(), 2, "{sent:#?}");
        assert_eq!(titles[0], "ok: 0 finding(s) · not pinned");
        assert!(titles[1].starts_with("bad: crashed"), "{titles:?}");
        assert_eq!(lenses[1]["range"]["start"]["line"], 4);
    }
}
