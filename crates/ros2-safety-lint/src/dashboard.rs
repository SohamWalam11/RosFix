//! `rosfix dashboard`: one page with the user's rosfix history and the current scan.
//!
//! The page is static HTML that renders a JSON payload in the browser. The payload comes from
//! an embedded `<script type="application/json" id="rosfix-data">` (the local file written by
//! `rosfix dashboard`) or, when that is absent, from `location.hash` as
//! `#v1=<base64url(zlib(JSON))>` (the hosted copy, see `crate::dashboard_web`). A URL fragment
//! is never sent to the server. The page makes no network requests of its own.

use crate::engine::Analysis;
use crate::history::{Entry, Scan};
use crate::status::{State, Status};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Version of the payload format, also the `v1=` prefix of the URL fragment.
pub const PAYLOAD_VERSION: u32 = 1;
/// Findings listed in the payload; the counts always cover all of them.
const MAX_FINDINGS: usize = 300;
/// Runs per workspace in the trend.
const MAX_RUNS: usize = 100;

/// The page's data: the current scan of `a` and the recorded `history` (oldest first), which
/// the caller has already limited to `period` (`7d`, `30d`, `90d` or `all`).
pub fn payload(a: &Analysis, st: &Status, history: &[Entry], period: &str) -> Value {
    let scan = crate::history::scan_of(a, 0);
    json!({
        "v": PAYLOAD_VERSION,
        "rosfix": env!("CARGO_PKG_VERSION"),
        "generated": crate::history::now(),
        "period": period,
        "scan": scan_json(a, st, &scan),
        "history": history_json(history, &scan.workspace),
    })
}

fn scan_json(a: &Analysis, st: &Status, scan: &Scan) -> Value {
    let fixable = a
        .diagnostics
        .iter()
        .filter(|d| {
            d.fix
                .as_ref()
                .is_some_and(|f| f.safety == crate::diag::FixSafety::Safe)
        })
        .count();
    let mut ds: Vec<_> = a.diagnostics.iter().collect();
    ds.sort_by_key(|d| (std::cmp::Reverse(d.severity), d.loc.file, d.loc.start));
    let findings: Vec<Value> = ds
        .iter()
        .take(MAX_FINDINGS)
        .map(|d| {
            let f = a.index.file(d.loc.file);
            json!({
                "file": f.rel_path,
                "line": f.line_col(d.loc.start).0,
                "rule": d.rule,
                "severity": d.severity.as_str(),
                "message": d.message,
                "help": d.help,
                "fix": d.fix.as_ref().map(|x| &x.description),
            })
        })
        .collect();
    let agents: Vec<Value> = st
        .agents
        .iter()
        .map(|ag| {
            json!({
                "id": ag.id,
                "title": ag.title,
                "state": match ag.state {
                    State::Ran => "ran",
                    State::Reused => "reused",
                    State::Idle => "idle",
                    State::NotSelected => "not selected",
                },
                "findings": ag.findings,
                "checked": ag.checked,
            })
        })
        .collect();
    json!({
        "workspace": scan.workspace,
        "distro": st.distro,
        "errors": scan.errors,
        "warnings": scan.warnings,
        "notes": scan.notes,
        "fixable": fixable,
        "packages": st.packages,
        "files": st.files_parsed,
        "launch_graphs": st.launch_graphs,
        "node_instances": st.node_instances,
        "rules": scan.rules,
        "findings": findings,
        "findings_total": a.diagnostics.len(),
        "agents": agents,
    })
}

fn history_json(history: &[Entry], workspace: &str) -> Value {
    #[derive(Default)]
    struct Cmd {
        count: usize,
        last: u64,
    }
    let mut commands: BTreeMap<&str, Cmd> = BTreeMap::new();
    let mut workspaces: BTreeMap<&str, usize> = BTreeMap::new();
    let mut fixes = 0;
    let mut durations: Vec<u64> = Vec::new();
    for e in history {
        let c = commands.entry(e.command.as_str()).or_default();
        c.count += 1;
        c.last = c.last.max(e.ts);
        if let Some(s) = &e.scan {
            *workspaces.entry(s.workspace.as_str()).or_default() += 1;
            fixes += s.fixes_written;
            durations.extend(s.duration_ms);
        }
    }
    // Over the runs that measured it; `null` when none did (older runs), never 0.
    let duration = (!durations.is_empty()).then(|| {
        json!({
            "runs": durations.len(),
            "avg_ms": durations.iter().sum::<u64>() / durations.len() as u64,
            "min_ms": durations.iter().min(),
            "max_ms": durations.iter().max(),
        })
    });
    let runs: Vec<&Entry> = history
        .iter()
        .filter(|e| e.scan.as_ref().is_some_and(|s| s.workspace == workspace))
        .collect();
    let runs: Vec<Value> = runs[runs.len().saturating_sub(MAX_RUNS)..]
        .iter()
        .map(|e| {
            let s = e.scan.as_ref().expect("filtered on scan");
            json!({
                "ts": e.ts,
                "command": e.command,
                "errors": s.errors,
                "warnings": s.warnings,
                "notes": s.notes,
                "fixes": s.fixes_written,
                "rules": s.rules,
                "ms": s.duration_ms,
            })
        })
        .collect();
    let commands: Vec<Value> = commands
        .iter()
        .map(|(name, c)| json!({"name": name, "count": c.count, "last": c.last}))
        .collect();
    json!({
        "runs_total": history.len(),
        "first": history.first().map(|e| e.ts),
        "workspaces": workspaces.len(),
        "fixes_written": fixes,
        "duration": duration,
        "commands": commands,
        "runs": runs,
    })
}

/// The dashboard page. With `data` (the payload as JSON text) the data is embedded; without
/// it, the page reads `location.hash` and is the copy served on the web.
pub fn page(data: Option<&str>) -> String {
    // Inside <script>, `<` could end the element; `<` is the same JSON string.
    let embedded = data.map_or(String::new(), |d| {
        format!(
            "<script type=\"application/json\" id=\"rosfix-data\">{}</script>\n",
            d.replace('<', "\\u003c")
                .replace('>', "\\u003e")
                .replace('&', "\\u0026")
        )
    });
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <meta name=\"color-scheme\" content=\"light dark\">\n\
         <title>rosfix dashboard</title>\n<style>{STYLE}</style></head>\n<body>\n\
         <div id=\"app\" class=\"app\"><p class=\"loading\">Reading your rosfix results</p></div>\n\
         <div id=\"tip\" class=\"tip\" role=\"tooltip\" hidden></div>\n\
         {embedded}<script>{HELPERS}{SCRIPT}</script>\n</body></html>\n"
    )
}

/// Graphite neutrals for every surface, one cobalt accent for the trace and the selection,
/// semantic red and amber for severity (always with an icon and a word). 4px spacing grid.
pub(crate) const STYLE: &str = r#"
:root {
  color-scheme: light;
  --page: #fafafa; --card: #ffffff; --raised: #f4f4f5; --ink: #171717; --ink-2: #525252; --ink-3: #737373;
  --hair: rgba(23,23,23,0.08); --grid: rgba(23,23,23,0.06);
  --accent: #2563eb; --accent-ink: #1d4ed8; --accent-wash: rgba(37,99,235,0.08);
  --crit: #dc2626; --warn: #d97706; --warn-ink: #b45309; --note: #737373; --good: #16a34a;
  --mono: ui-monospace, "SF Mono", "Cascadia Mono", "JetBrains Mono", Menlo, Consolas, monospace;
  --ease: cubic-bezier(0.22, 1, 0.36, 1);
  --shadow: 0 1px 2px rgba(0,0,0,0.05);
}
@media (prefers-color-scheme: dark) {
  :root:where(:not([data-theme="light"])) {
    color-scheme: dark;
    --page: #141415; --card: #19191b; --raised: #232325; --ink: #ededed; --ink-2: #a1a1a6; --ink-3: #85858b;
    --hair: rgba(237,237,237,0.08); --grid: rgba(237,237,237,0.06);
    --accent: #5b8def; --accent-ink: #8fb0f5; --accent-wash: rgba(91,141,239,0.12);
    --crit: #e5484d; --warn: #f5a524; --warn-ink: #f5a524; --note: #85858b; --good: #4cc38a; --shadow: none;
  }
}
:root[data-theme="dark"] {
  color-scheme: dark;
  --page: #141415; --card: #19191b; --raised: #232325; --ink: #ededed; --ink-2: #a1a1a6; --ink-3: #85858b;
  --hair: rgba(237,237,237,0.08); --grid: rgba(237,237,237,0.06);
  --accent: #5b8def; --accent-ink: #8fb0f5; --accent-wash: rgba(91,141,239,0.12);
  --crit: #e5484d; --warn: #f5a524; --warn-ink: #f5a524; --note: #85858b; --good: #4cc38a; --shadow: none;
}
* { box-sizing: border-box; }
html { scroll-padding-top: 64px; }
body { margin: 0; background: var(--page); color: var(--ink);
  font: 400 14px/20px system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif; }
.app { max-width: 1280px; margin: 0 auto; padding: 0 32px 64px; }
.loading { padding: 96px 0; color: var(--ink-3); text-align: center; }
h1, h2, h3, p { margin: 0; }
h1 { font-size: 28px; line-height: 1.15; font-weight: 500; letter-spacing: -0.01em; }
h2 { font-size: 18px; line-height: 24px; font-weight: 500; }
h3 { font-size: 14px; line-height: 20px; font-weight: 500; }
.mono, code { font-family: var(--mono); font-size: 12px; }
.num { font-variant-numeric: tabular-nums; }
.sec { color: var(--ink-2); } .muted { color: var(--ink-3); }
button { font: inherit; color: inherit; background: none; border: 0; padding: 0; cursor: pointer; }
:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 6px; }
svg.i { width: 16px; height: 16px; flex: none; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
.crit-c { color: var(--crit); } .warn-c { color: var(--warn); } .note-c { color: var(--note); } .good-c { color: var(--good); }

/* header */
.top { display: flex; gap: 16px; align-items: center; justify-content: space-between; padding: 24px 0 0; }
.wordmark { display: flex; align-items: center; gap: 8px; font-size: 15px; font-weight: 500; }
.wordmark .glyph { width: 20px; height: 20px; color: var(--accent); }
.wordmark .slash { color: var(--ink-3); font-weight: 400; }
.wordmark .ws { color: var(--ink-2); font-weight: 400; overflow-wrap: anywhere; }
.seg { display: inline-flex; padding: 2px; gap: 2px; border-radius: 8px; background: var(--raised); }
.seg button { width: 28px; height: 28px; display: grid; place-items: center; border-radius: 6px; color: var(--ink-3);
  transition: background-color 150ms var(--ease), color 150ms var(--ease); }
.seg button:hover { color: var(--ink); }
.seg button[aria-pressed="true"] { background: var(--card); color: var(--ink); box-shadow: var(--shadow), 0 0 0 1px var(--hair); }
nav.tabs { position: sticky; top: 0; z-index: 5; display: flex; gap: 24px; overflow-x: auto; scrollbar-width: none;
  margin-top: 16px; background: var(--page); border-bottom: 1px solid var(--hair); }
nav.tabs::-webkit-scrollbar { display: none; }
nav.tabs a { padding: 12px 0; margin-bottom: -1px; color: var(--ink-3); text-decoration: none; white-space: nowrap; border-bottom: 2px solid transparent;
  transition: color 150ms var(--ease), border-color 150ms var(--ease); }
nav.tabs a:hover { color: var(--ink); }
nav.tabs a.on { color: var(--ink); border-bottom-color: var(--ink); }
nav.tabs .count { color: var(--ink-3); margin-left: 4px; }

/* sections */
main > section { margin-top: 48px; animation: rise 400ms var(--ease) both; }
main > section:first-child { margin-top: 32px; }
@keyframes rise { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: none; } }
.head { display: flex; flex-wrap: wrap; gap: 4px 16px; align-items: baseline; justify-content: space-between; margin-bottom: 16px; }
.card { background: var(--card); border-radius: 12px; box-shadow: var(--shadow), 0 0 0 1px var(--hair); min-width: 0; }
.pad { padding: 20px; }

/* verdict and figures */
.verdict { display: flex; gap: 12px; align-items: flex-start; }
.verdict svg.i { width: 24px; height: 24px; margin-top: 2px; }
.verdict .sec { margin-top: 4px; max-width: 640px; }
.meta { margin-top: 8px; display: flex; flex-wrap: wrap; gap: 4px 16px; color: var(--ink-3); font-family: var(--mono); font-size: 12px; }
.stats { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 12px; margin-top: 24px; }
.stats.three { grid-template-columns: repeat(3, minmax(0, 1fr)); }
.stat { padding: 16px 20px; display: grid; gap: 4px; text-align: left; transition: box-shadow 150ms var(--ease); }
button.stat:hover { box-shadow: var(--shadow), 0 0 0 1px var(--ink-3); }
.stat .label { display: flex; align-items: center; gap: 8px; color: var(--ink-2); }
.stat .fig { font-size: 32px; line-height: 40px; font-weight: 500; font-variant-numeric: tabular-nums; }
.stat .change { font-size: 12px; color: var(--ink-3); }
.change.worse { color: var(--crit); } .change.better { color: var(--good); }
.stat code { color: var(--ink-2); }

/* the trace: main chart and ranked list */
.split { display: grid; grid-template-columns: minmax(0, 2fr) minmax(0, 1fr); gap: 12px; margin-top: 12px; }
.chart-head { display: flex; justify-content: space-between; gap: 8px; align-items: baseline; margin-bottom: 12px; }
svg.trace { display: block; max-width: 100%; }
svg.trace .gx, svg.trace .gy { stroke: var(--grid); stroke-width: 1; }
svg.trace .base { stroke: var(--hair); stroke-width: 1; }
svg.trace .line { fill: none; stroke: var(--accent); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
svg.trace .area { fill: var(--accent-wash); }
svg.trace .pt { fill: var(--card); stroke: var(--accent); stroke-width: 2; }
svg.trace .cross { stroke: var(--ink-3); stroke-width: 1; stroke-dasharray: 2 4; }
svg.trace text { fill: var(--ink-3); font: 11px var(--mono); }
svg.trace .val { fill: var(--ink); font-size: 12px; }
.trace-empty { height: 280px; display: grid; place-items: center; text-align: center; color: var(--ink-3); padding: 0 24px;
  background-image: linear-gradient(var(--grid) 1px, transparent 1px), linear-gradient(90deg, var(--grid) 1px, transparent 1px);
  background-size: 32px 32px; border-radius: 8px; }
.trace-empty span { background: var(--card); padding: 4px 8px; border-radius: 6px; }
.rank { display: grid; gap: 2px; }
.rank-row { display: grid; grid-template-columns: 56px minmax(0, 1fr) 40px; gap: 12px; align-items: center; height: 32px; padding: 0 8px;
  border-radius: 8px; text-align: left; width: 100%; transition: background-color 150ms var(--ease); }
.rank.wide .rank-row { grid-template-columns: 96px minmax(0, 1fr) 40px; }
button.rank-row:hover, .rank-row.on { background: var(--raised); }
.rank-row .bar { height: 4px; border-radius: 2px; background: var(--ink-3); opacity: 0.45; min-width: 2px; }
.rank-row.lead .bar, .rank-row.on .bar { background: var(--accent); opacity: 1; }
.rank-row .n { text-align: right; color: var(--ink-2); font: 12px var(--mono); font-variant-numeric: tabular-nums; }
.more { margin-top: 8px; padding: 0 8px; }
.tip { position: fixed; z-index: 20; pointer-events: none; background: var(--card); color: var(--ink); border-radius: 8px;
  box-shadow: 0 8px 24px rgba(0,0,0,0.12), 0 0 0 1px var(--hair); padding: 8px 12px; font-size: 12px; line-height: 16px; max-width: 280px; }
.tip .t { font-weight: 500; margin-bottom: 4px; } .tip .r { color: var(--ink-2); }

/* findings */
.toolbar { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 12px; }
.search { position: relative; flex: 1 1 240px; min-width: 0; }
.search svg.i { position: absolute; left: 12px; top: 10px; color: var(--ink-3); pointer-events: none; }
.search input { width: 100%; height: 36px; padding: 0 12px 0 36px; border-radius: 8px; border: 0; background: var(--card); color: var(--ink);
  font: inherit; box-shadow: 0 0 0 1px var(--hair); }
.search input:focus { outline: none; box-shadow: 0 0 0 2px var(--accent); }
.filter { display: inline-flex; align-items: center; gap: 8px; height: 36px; padding: 0 12px; border-radius: 8px; background: var(--card);
  box-shadow: 0 0 0 1px var(--hair); color: var(--ink-2); transition: background-color 150ms var(--ease), color 150ms var(--ease); }
.filter[aria-pressed="false"] { background: transparent; color: var(--ink-3); box-shadow: 0 0 0 1px var(--hair); }
.filter[aria-pressed="false"] svg.i { color: var(--ink-3); }
.filter .c { font: 12px var(--mono); color: var(--ink-3); }
select.rules { height: 36px; padding: 0 8px; border-radius: 8px; border: 0; background: var(--card); color: var(--ink); font: inherit;
  box-shadow: 0 0 0 1px var(--hair); }
.ghost { height: 36px; padding: 0 12px; border-radius: 8px; color: var(--ink-2); transition: background-color 150ms var(--ease); }
.ghost:hover { background: var(--raised); color: var(--ink); }
.note-line { min-height: 20px; margin-bottom: 8px; color: var(--ink-3); display: flex; gap: 8px; align-items: center; }
.link { color: var(--accent-ink); }
.file { margin-bottom: 12px; overflow: hidden; }
.file > summary { list-style: none; cursor: pointer; display: flex; gap: 8px; align-items: center; min-height: 44px; padding: 8px 12px 8px 16px;
  border-radius: 12px; transition: background-color 150ms var(--ease); }
.file > summary::-webkit-details-marker { display: none; }
.file > summary:hover { background: var(--raised); }
.file > summary .chev { color: var(--ink-3); transition: transform 150ms var(--ease); }
.file[open] > summary .chev { transform: rotate(90deg); }
.file[open] > summary { border-radius: 12px 12px 0 0; }
.path { font: 12px/16px var(--mono); flex: 1 1 auto; min-width: 0; overflow-wrap: break-word; }
.path .dir { color: var(--ink-3); }
.tally { color: var(--ink-3); font-size: 12px; white-space: nowrap; }
.icon-btn { width: 28px; height: 28px; display: grid; place-items: center; border-radius: 6px; color: var(--ink-3); flex: none;
  transition: background-color 150ms var(--ease), color 150ms var(--ease); }
.icon-btn:hover { background: var(--raised); color: var(--ink); }
.file > summary .icon-btn { opacity: 0; }
.file > summary:hover .icon-btn, .file > summary .icon-btn:focus-visible { opacity: 1; }
.row { display: grid; grid-template-columns: 96px minmax(0, 1fr); gap: 16px; padding: 12px 16px; border-top: 1px solid var(--hair); }
.probe { display: inline-flex; align-items: center; gap: 8px; height: 20px; font: 12px var(--mono); color: var(--ink-2); text-align: left; }
.probe:hover { color: var(--accent-ink); }
.probe .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
.dot.crit { background: var(--crit); } .dot.warn { background: var(--warn); } .dot.note { background: var(--note); }
.row .body { min-width: 0; }
.row .line1 { display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: baseline; }
.sevword { font-size: 12px; font-weight: 500; }
.sevword.crit { color: var(--crit); } .sevword.warn { color: var(--warn-ink); } .sevword.note { color: var(--ink-3); }
.tag { font: 12px/18px var(--mono); padding: 0 6px; border-radius: 4px; background: var(--raised); color: var(--ink-2);
  box-shadow: inset 0 -1px 0 var(--hair); transition: color 150ms var(--ease); }
.tag:hover { color: var(--accent-ink); }
.msg { margin-top: 4px; overflow-wrap: anywhere; }
.extra { margin-top: 8px; display: grid; gap: 4px; color: var(--ink-2); font-size: 13px; }
.extra .k { color: var(--ink-3); margin-right: 8px; }
.extra .fix { color: var(--ink); }
.empty { padding: 40px 24px; text-align: center; color: var(--ink-3); }

/* tables, agents, footer */
table { width: 100%; border-collapse: collapse; }
th { text-align: left; color: var(--ink-3); font-weight: 400; font-size: 12px; padding: 12px 16px; border-bottom: 1px solid var(--hair); }
td { padding: 12px 16px; border-bottom: 1px solid var(--hair); }
tr:last-child td { border-bottom: 0; }
th.r, td.r { text-align: right; font-variant-numeric: tabular-nums; }
.scroll { overflow-x: auto; }
.agents { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(280px, 100%), 1fr)); gap: 12px; }
.agent { padding: 16px 20px; display: grid; gap: 8px; align-content: start; }
.agent .h { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
.state { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--ink-3); }
.state .dot { width: 6px; height: 6px; border-radius: 50%; background: var(--ink-3); }
.state.ran .dot { background: var(--accent); }
.tags { display: flex; flex-wrap: wrap; gap: 4px; }
details.idle { margin-top: 12px; }
details.idle > summary { cursor: pointer; color: var(--ink-3); width: max-content; }
footer { margin-top: 64px; padding-top: 16px; border-top: 1px solid var(--hair); color: var(--ink-3); font-size: 12px; display: grid; gap: 4px; }
.error-box { margin-top: 64px; max-width: 560px; }
.error-box p { margin-top: 8px; color: var(--ink-2); }

@media (max-width: 900px) {
  .split { grid-template-columns: minmax(0, 1fr); }
  .stats, .stats.three { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
@media (max-width: 560px) {
  .app { padding: 0 16px 48px; }
  h1 { font-size: 22px; line-height: 28px; }
  .stat .fig { font-size: 24px; line-height: 32px; }
  .row { grid-template-columns: minmax(0, 1fr); gap: 4px; }
  .trace-empty { height: 200px; }
  .file > summary .icon-btn { opacity: 1; }
}
@media (prefers-reduced-motion: reduce) { * { animation: none !important; transition: none !important; } }
@media print {
  nav.tabs, .toolbar, .seg, .icon-btn, .tip { display: none !important; }
  body { background: #fff; } .file { break-inside: avoid; } main > section { animation: none; }
}
"#;

/// Icons, element builders, number formats, tooltips, the theme switch and the data loader,
/// shared with the creator console (`crate::dashboard_admin`).
pub(crate) const HELPERS: &str = r##"
"use strict";
const app = document.getElementById("app");
const tipEl = document.getElementById("tip");
const NS = "http://www.w3.org/2000/svg";
const SEV = {
  error: { word: "Error", many: "errors", cls: "crit", icon: "x" },
  warning: { word: "Warning", many: "warnings", cls: "warn", icon: "alert" },
  info: { word: "Note", many: "notes", cls: "note", icon: "info" },
};
// Line icons (24px grid, 1.5 stroke), drawn inline so the page loads nothing.
const ICONS = {
  x: [["circle", { cx: 12, cy: 12, r: 10 }], ["path", { d: "m15 9-6 6" }], ["path", { d: "m9 9 6 6" }]],
  alert: [["path", { d: "m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" }], ["path", { d: "M12 9v4" }], ["path", { d: "M12 17h.01" }]],
  info: [["circle", { cx: 12, cy: 12, r: 10 }], ["path", { d: "M12 16v-4" }], ["path", { d: "M12 8h.01" }]],
  check: [["circle", { cx: 12, cy: 12, r: 10 }], ["path", { d: "m9 12 2 2 4-4" }]],
  copy: [["rect", { x: 8, y: 8, width: 14, height: 14, rx: 2 }], ["path", { d: "M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" }]],
  done: [["path", { d: "M20 6 9 17l-5-5" }]],
  chev: [["path", { d: "m9 18 6-6-6-6" }]],
  search: [["circle", { cx: 11, cy: 11, r: 8 }], ["path", { d: "m21 21-4.3-4.3" }]],
  sun: [["circle", { cx: 12, cy: 12, r: 4 }], ["path", { d: "M12 2v2M12 20v2m-7.07-17.07 1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41" }]],
  moon: [["path", { d: "M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" }]],
  auto: [["rect", { x: 2, y: 3, width: 20, height: 14, rx: 2 }], ["path", { d: "M8 21h8M12 17v4" }]],
  // the mark: a node graph, three nodes and their links
  mark: [["circle", { cx: 5, cy: 6, r: 2.5 }], ["circle", { cx: 19, cy: 6, r: 2.5 }], ["circle", { cx: 12, cy: 18, r: 2.5 }], ["path", { d: "M7.5 6h9M6.3 8.2l4.4 7.6M17.7 8.2l-4.4 7.6" }]],
};
function svg(tag, attrs, ...kids) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
  for (const k of kids) e.append(k);
  return e;
}
function icon(name, cls) {
  const s = svg("svg", { class: "i" + (cls ? " " + cls : ""), viewBox: "0 0 24 24", "aria-hidden": "true" });
  for (const [t, a] of ICONS[name]) s.append(svg(t, a));
  return s;
}
function el(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (/^on[a-z]+$/.test(k)) e.addEventListener(k.slice(2), v);
    else if (v !== false && v !== null && v !== undefined) e.setAttribute(k, v === true ? "" : v);
  }
  for (const k of kids.flat()) if (k !== null && k !== undefined && k !== false) e.append(k instanceof Node ? k : String(k));
  return e;
}
const fmt = n => Number(n || 0).toLocaleString();
const date = ts => ts ? new Date(ts * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" }) : "-";
const day = ts => new Date(ts * 1000).toLocaleDateString(undefined, { month: "short", day: "numeric" });
const ago = ts => {
  const s = Math.max(0, Date.now() / 1000 - ts);
  if (s < 90) return "just now";
  if (s < 5400) return Math.round(s / 60) + " min ago";
  if (s < 129600) return Math.round(s / 3600) + " h ago";
  return Math.round(s / 86400) + " days ago";
};
const base = p => (p || "").replace(/[\\/]+$/, "").split(/[\\/]/).pop() || "workspace";
const count = (n, one, many) => `${fmt(n)} ${n === 1 ? one : many}`;
const cap = s => s[0].toUpperCase() + s.slice(1);
const ms = v => v >= 1000 ? (v / 1000).toFixed(1) + " s" : fmt(v) + " ms";
const periodText = p => !p || p === "all" ? "all recorded runs" : `last ${parseInt(p, 10)} days`;

function showTip(x, y, title, lines) {
  tipEl.replaceChildren(el("div", { class: "t" }, title), ...lines.map(l => el("div", { class: "r" }, l)));
  tipEl.hidden = false;
  const r = tipEl.getBoundingClientRect();
  tipEl.style.left = Math.max(8, Math.min(window.innerWidth - r.width - 8, x + 12)) + "px";
  tipEl.style.top = Math.max(8, y - r.height - 12) + "px";
}
const hideTip = () => { tipEl.hidden = true; };
async function copy(text, btn) {
  try { await navigator.clipboard.writeText(text); } catch { return; }
  const old = btn.firstChild; btn.replaceChildren(icon("done")); btn.setAttribute("aria-label", "Copied");
  setTimeout(() => { btn.replaceChildren(old); btn.setAttribute("aria-label", "Copy " + text); }, 1200);
}
const copyBtn = text => el("button", { class: "icon-btn", type: "button", "aria-label": "Copy " + text, title: "Copy " + text,
  onclick: ev => { ev.preventDefault(); ev.stopPropagation(); copy(text, ev.currentTarget); } }, icon("copy"));

// theme: auto, light or dark, remembered in this browser only
function getTheme() { try { return localStorage.getItem("rosfix-theme") || "auto"; } catch { return "auto"; } }
function setTheme(t) {
  if (t === "auto") delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = t;
  try { localStorage.setItem("rosfix-theme", t); } catch {}
}
setTheme(getTheme());

async function load() {
  const embedded = document.getElementById("rosfix-data");
  if (embedded) return JSON.parse(embedded.textContent);
  const m = location.hash.match(/^#v1=([A-Za-z0-9_-]+)$/);
  if (!m) return null;
  let b = m[1].replace(/-/g, "+").replace(/_/g, "/");
  while (b.length % 4) b += "=";
  const bytes = Uint8Array.from(atob(b), c => c.charCodeAt(0));
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate"));
  return JSON.parse(await new Response(stream).text());
}
"##;

const SCRIPT: &str = r##"
// ---- the trace: findings per run, drawn like an instrument on graph paper
function traceBox(runs) {
  // Drawn at the box's real pixel width, so the 11px labels stay 11px on every screen.
  const box = el("div", {});
  let last = 0;
  new ResizeObserver(es => {
    const w = Math.round(es[0].contentRect.width);
    if (w > 0 && w !== last) { last = w; box.replaceChildren(trace(runs, w)); }
  }).observe(box);
  return box;
}
function trace(runs, W) {
  const H = W < 480 ? 200 : 280, L = 40, R = 32, T = 16, B = 28;
  const ys = runs.map(r => r.errors + r.warnings + r.notes);
  const max = Math.max(4, ...ys);
  const step = Math.max(1, Math.ceil(max / 4));
  const top = step * 4;
  const x = i => runs.length === 1 ? L : L + i * (W - L - R) / (runs.length - 1);
  const y = v => T + (H - T - B) * (1 - v / top);
  const s = svg("svg", { class: "trace", width: W, height: H, viewBox: `0 0 ${W} ${H}`, role: "img",
    "aria-label": `Findings per run, oldest first: ${ys.join(", ")}` });
  const short = runs[runs.length - 1].ts - runs[0].ts < 36 * 3600;
  const tickLabel = ts => short ? new Date(ts * 1000).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }) : day(ts);
  for (let v = 0; v <= top; v += step) {
    s.append(svg("line", { class: v ? "gy" : "base", x1: L, x2: W - R, y1: y(v), y2: y(v) }));
    s.append(svg("text", { x: L - 8, y: y(v) + 4, "text-anchor": "end" }, String(v)));
  }
  const n = runs.length, ticks = Math.max(2, Math.min(n, Math.floor((W - L - R) / 96)));
  for (let k = 0; k < Math.min(ticks, n); k++) {
    const i = n === 1 ? 0 : Math.round(k * (n - 1) / (Math.min(ticks, n) - 1));
    if (k > 0 && k < Math.min(ticks, n) - 1) s.append(svg("line", { class: "gx", x1: x(i), x2: x(i), y1: T, y2: H - B }));
    s.append(svg("text", { x: x(i), y: H - 8, "text-anchor": k === 0 ? "start" : k === Math.min(ticks, n) - 1 ? "end" : "middle" }, tickLabel(runs[i].ts)));
  }
  const pts = ys.map((v, i) => `${x(i)},${y(v)}`).join(" ");
  if (n > 1) s.append(svg("polygon", { class: "area", points: `${x(0)},${y(0)} ${pts} ${x(n - 1)},${y(0)}` }));
  s.append(svg("polyline", { class: "line", points: pts }));
  s.append(svg("circle", { class: "pt", cx: x(n - 1), cy: y(ys[n - 1]), r: 4 }));
  s.append(svg("text", { class: "val", x: x(n - 1) + 8, y: y(ys[n - 1]) + 4 }, String(ys[n - 1])));
  const cross = svg("line", { class: "cross", y1: T, y2: H - B, x1: 0, x2: 0, visibility: "hidden" });
  const mark = svg("circle", { class: "pt", r: 4, cx: 0, cy: 0, visibility: "hidden" });
  s.append(cross, mark);
  s.addEventListener("pointermove", ev => {
    const box = s.getBoundingClientRect();
    const px = (ev.clientX - box.left) * W / box.width;
    const i = n === 1 ? 0 : Math.max(0, Math.min(n - 1, Math.round((px - L) / ((W - L - R) / (n - 1)))));
    const r = runs[i];
    for (const e of [cross, mark]) e.setAttribute("visibility", "visible");
    cross.setAttribute("x1", x(i)); cross.setAttribute("x2", x(i));
    mark.setAttribute("cx", x(i)); mark.setAttribute("cy", y(ys[i]));
    showTip(ev.clientX, ev.clientY, `${date(r.ts)}, rosfix ${r.command}`, [
      count(ys[i], "finding", "findings"),
      `${fmt(r.errors)} errors, ${fmt(r.warnings)} warnings, ${fmt(r.notes)} notes`,
      r.fixes ? `${count(r.fixes, "fix", "fixes")} written` : null,
      r.ms !== undefined && r.ms !== null ? `analysed in ${ms(r.ms)}` : null,
    ].filter(Boolean));
  });
  s.addEventListener("pointerleave", () => { hideTip(); for (const e of [cross, mark]) e.setAttribute("visibility", "hidden"); });
  return s;
}

// ---- a ranked list with thin bars; the leader carries the accent
function ranked(entries, { onPick, active, wide, unit = "finding", units = "findings", limit = 8 } = {}) {
  if (!entries.length) return el("div", { class: "empty" }, "Nothing yet");
  const top = entries.slice(0, limit), max = top[0][1];
  const rows = top.map(([k, n], i) => {
    const inner = [el("span", { class: "mono" }, k),
      el("span", {}, el("div", { class: "bar", style: `width:${(100 * n / max).toFixed(1)}%` })),
      el("span", { class: "n" }, fmt(n))];
    const cls = "rank-row" + (i === 0 ? " lead" : "") + (active === k ? " on" : "");
    return onPick
      ? el("button", { class: cls, type: "button", "aria-pressed": active === k ? "true" : "false",
          "aria-label": `${k}, ${count(n, unit, units)}, show only ${k}`, onclick: () => onPick(k) }, ...inner)
      : el("div", { class: cls }, ...inner);
  });
  const box = el("div", { class: "rank" + (wide ? " wide" : "") }, ...rows);
  if (entries.length > top.length) box.append(el("div", { class: "more muted" }, `${entries.length - top.length} more`));
  return box;
}

function change(now, before, ref = "last run") {
  if (before === undefined || before === null) return el("span", { class: "change" }, "first recorded run");
  const d = now - before;
  if (d === 0) return el("span", { class: "change" }, `same as ${ref}`);
  return el("span", { class: "change " + (d > 0 ? "worse" : "better") }, `${d > 0 ? "+" : "−"}${fmt(Math.abs(d))} vs ${ref}`);
}

// ---- page
function render(d) {
  const s = d.scan, h = d.history, runs = h.runs || [];
  // The command records the current scan as the last run: compare with the one before.
  const prev = runs.length >= 2 ? runs[runs.length - 2] : null;
  const total = s.errors + s.warnings + s.notes;
  const st = { q: "", sev: { error: true, warning: true, info: true }, rule: "" };
  const fromWeb = !document.getElementById("rosfix-data");

  // header
  const seg = el("div", { class: "seg", role: "group", "aria-label": "Theme" });
  const drawSeg = () => seg.replaceChildren(...[["auto", "Match the system"], ["light", "Light"], ["dark", "Dark"]].map(([t, label]) =>
    el("button", { type: "button", "aria-pressed": getTheme() === t ? "true" : "false", "aria-label": label, title: label,
      onclick: () => { setTheme(t); drawSeg(); } }, icon(t === "auto" ? "auto" : t === "light" ? "sun" : "moon"))));
  drawSeg();
  const header = el("header", { class: "top" },
    el("div", { class: "wordmark" }, icon("mark", "glyph"), "rosfix", el("span", { class: "slash" }, "/"), el("span", { class: "ws" }, base(s.workspace))),
    seg);
  const sections = [["overview", "Overview", null], ["findings", "Findings", s.findings_total], ["trends", "Trends", null], ["usage", "Usage", null], ["agents", "Agents", s.agents.length]];
  const nav = el("nav", { class: "tabs", "aria-label": "Sections" }, ...sections.map(([id, t, c]) =>
    el("a", { href: "#" + id, "data-id": id }, t, c !== null ? el("span", { class: "count num" }, fmt(c)) : null)));
  nav.addEventListener("click", ev => {
    const a = ev.target.closest("a"); if (!a) return;
    ev.preventDefault();  // keep the data in the address: never replace the # part
    go(a.dataset.id);
  });

  // overview: the verdict, four figures, then the trace and the ranked rules
  const verdict = s.errors
    ? [icon("x", "crit-c"), `${count(s.errors, "error", "errors")} to fix`, "Errors make a node fail or misbehave at runtime. They are listed first under Findings"]
    : s.warnings
      ? [icon("alert", "warn-c"), `No errors, ${count(s.warnings, "warning", "warnings")}`, "Warnings are likely problems: a value that is ignored, or a dependency that installs may miss"]
      : [icon("check", "good-c"), total ? "No errors or warnings" : "Nothing found", total ? `${count(s.notes, "note", "notes")} for information` : "rosfix checked this workspace and found no problems"];
  const figure = (key, n, before) => {
    const v = SEV[key];
    return el("button", { class: "card stat", type: "button", title: `Show only ${v.many}`,
      onclick: () => { st.sev = { error: false, warning: false, info: false, [key]: true }; st.rule = ""; drawFindings(); go("findings"); } },
      el("span", { class: "label" }, icon(v.icon, v.cls + "-c"), cap(v.many)),
      el("span", { class: "fig" }, fmt(n)), change(n, before));
  };
  const overview = el("section", { id: "overview" },
    el("div", { class: "verdict" }, verdict[0], el("div", {}, el("h1", {}, verdict[1]), el("p", { class: "sec" }, verdict[2]))),
    el("div", { class: "meta" },
      el("span", {}, `rosfix ${d.rosfix}`), el("span", {}, `ROS ${s.distro || "distribution unknown"}`),
      el("span", {}, periodText(d.period)),
      el("span", { title: date(d.generated) }, `scanned ${ago(d.generated)}`),
      el("span", {}, `${fmt(s.packages)} packages, ${fmt(s.files)} files, ${fmt(s.launch_graphs)} launch graphs, ${fmt(s.node_instances)} nodes`)),
    el("div", { class: "stats" },
      figure("error", s.errors, prev && prev.errors),
      figure("warning", s.warnings, prev && prev.warnings),
      figure("info", s.notes, prev && prev.notes),
      el("div", { class: "card stat" },
        el("span", { class: "label" }, "Safe automatic fixes"),
        el("span", { class: "fig" }, fmt(s.fixable)),
        s.fixable ? el("span", { class: "change" }, el("code", {}, "rosfix fix --write")) : el("span", { class: "change" }, "none available"))),
    el("div", { class: "split" },
      el("div", { class: "card pad" },
        el("div", { class: "chart-head" }, el("h3", {}, "Findings per run"), el("span", { class: "muted" }, runs.length ? count(runs.length, "run", "runs") + " recorded" : "")),
        runs.length >= 2 ? traceBox(runs)
          : el("div", { class: "trace-empty" }, el("span", {}, runs.length ? "One run recorded. The trace starts with your next rosfix check" : "No runs recorded yet. Every rosfix check adds a point"))),
      el("div", { class: "card pad" },
        el("div", { class: "chart-head" }, el("h3", {}, "Findings by rule"), el("span", { class: "muted" }, "select to filter")),
        el("div", { id: "rank" }))));

  // findings
  const input = el("input", { type: "search", placeholder: "Search", "aria-label": "Search findings" });
  input.addEventListener("input", () => { st.q = input.value.trim().toLowerCase(); drawFindings(); });
  const counts = { error: 0, warning: 0, info: 0 };
  for (const f of s.findings) counts[f.severity] = (counts[f.severity] || 0) + 1;
  const filters = Object.keys(SEV).map(k => el("button", { class: "filter", type: "button", "aria-pressed": "true", "data-sev": k,
    onclick: () => { st.sev[k] = !st.sev[k]; drawFindings(); } },
    icon(SEV[k].icon, SEV[k].cls + "-c"), cap(SEV[k].many), el("span", { class: "c" }, fmt(counts[k]))));
  const ruleIds = [...new Set(s.findings.map(f => f.rule))].sort();
  const sel = el("select", { class: "rules", "aria-label": "Rule" }, el("option", { value: "" }, "All rules"), ...ruleIds.map(r => el("option", { value: r }, r)));
  sel.addEventListener("change", () => { st.rule = sel.value; drawFindings(); });
  const fold = el("button", { class: "ghost", type: "button" }, "Collapse all");
  fold.addEventListener("click", () => {
    const open = fold.textContent === "Expand all";
    list.querySelectorAll("details.file").forEach(x => { x.open = open; });
    fold.textContent = open ? "Collapse all" : "Expand all";
  });
  const noteLine = el("div", { class: "note-line" });
  const list = el("div", {});
  const findings = el("section", { id: "findings" },
    el("div", { class: "head" }, el("h2", {}, "Findings"),
      s.findings_total > s.findings.length ? el("span", { class: "muted" }, `First ${fmt(s.findings.length)} of ${fmt(s.findings_total)}, errors first. rosfix check lists all`) : null),
    el("div", { class: "toolbar" }, el("label", { class: "search" }, icon("search"), input), ...filters, sel, fold), noteLine, list);

  function pickRule(r) { st.rule = st.rule === r ? "" : r; drawFindings(); go("findings"); }
  function drawFindings() {
    sel.value = st.rule;
    for (const b of filters) b.setAttribute("aria-pressed", st.sev[b.dataset.sev] ? "true" : "false");
    const ruleEntries = Object.entries(s.rules).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
    document.getElementById("rank").replaceChildren(ranked(ruleEntries, { onPick: pickRule, active: st.rule }));
    const q = st.q;
    const shown = s.findings.filter(f => st.sev[f.severity] !== false && (!st.rule || f.rule === st.rule) &&
      (!q || `${f.file} ${f.rule} ${f.message} ${f.help || ""} ${f.fix || ""}`.toLowerCase().includes(q)));
    noteLine.replaceChildren(...(shown.length !== s.findings.length ? [`${count(shown.length, "finding", "findings")} shown`,
      el("button", { class: "link", type: "button", onclick: () => { st.q = ""; input.value = ""; st.rule = ""; st.sev = { error: true, warning: true, info: true }; drawFindings(); } }, "Clear filters")] : []));
    if (!s.findings_total) { list.replaceChildren(el("div", { class: "card empty" }, "No findings in this workspace")); return; }
    if (!shown.length) { list.replaceChildren(el("div", { class: "card empty" }, "No finding matches these filters")); return; }
    const byFile = new Map();
    for (const f of shown) { if (!byFile.has(f.file)) byFile.set(f.file, []); byFile.get(f.file).push(f); }
    const rank = f => f.severity === "error" ? 0 : f.severity === "warning" ? 1 : 2;
    const files = [...byFile].sort((a, b) => Math.min(...a[1].map(rank)) - Math.min(...b[1].map(rank)) || a[0].localeCompare(b[0]));
    list.replaceChildren(...files.map(([file, fs]) => {
      const c = { error: 0, warning: 0, info: 0 };
      fs.forEach(f => { c[f.severity]++; });
      const cut = file.lastIndexOf("/");
      const tally = Object.keys(c).filter(k => c[k]).map(k => count(c[k], SEV[k].word.toLowerCase(), SEV[k].many)).join(", ");
      return el("details", { class: "card file", open: true },
        el("summary", {}, icon("chev", "chev"),
          el("span", { class: "path" }, cut >= 0 ? el("span", { class: "dir" }, ...file.slice(0, cut + 1).split("/").filter(Boolean).flatMap(p => [p + "/", el("wbr", {})])) : null, file.slice(cut + 1)),
          el("span", { class: "tally" }, tally), copyBtn(file)),
        ...fs.sort((a, b) => a.line - b.line).map(f => {
          const v = SEV[f.severity] || SEV.info;
          return el("div", { class: "row" },
            el("div", {}, el("button", { class: "probe", type: "button", title: `Copy ${file}:${f.line}`,
              onclick: ev => copy(`${file}:${f.line}`, ev.currentTarget) }, el("span", { class: "dot " + v.cls }), `:${f.line}`)),
            el("div", { class: "body" },
              el("div", { class: "line1" }, el("span", { class: "sevword " + v.cls }, v.word),
                el("button", { class: "tag", type: "button", title: `Show only ${f.rule}; explain it with rosfix explain ${f.rule}`, onclick: () => pickRule(f.rule) }, f.rule)),
              el("div", { class: "msg" }, f.message),
              (f.help || f.fix) ? el("div", { class: "extra" },
                f.help ? el("div", {}, el("span", { class: "k" }, "Why"), f.help) : null,
                f.fix ? el("div", { class: "fix" }, el("span", { class: "k" }, "Fix"), f.fix) : null) : null));
        }));
    }));
  }

  // trends: per-rule change since the first recorded run
  const trends = el("section", { id: "trends" }, el("div", { class: "head" }, el("h2", {}, "Trends"),
    runs.length ? el("span", { class: "muted" }, `${count(runs.length, "run", "runs")} since ${day(runs[0].ts)}`) : null));
  if (runs.length < 2) {
    trends.append(el("div", { class: "card empty" }, "Trends need two recorded runs in this workspace"));
  } else {
    const first = runs[0].rules || {}, now = s.rules || {};
    const ids = [...new Set([...Object.keys(first), ...Object.keys(now)])];
    const rows = ids.map(r => [r, first[r] || 0, now[r] || 0]).filter(([, a, b]) => a !== b || b > 0)
      .sort((p, q) => (q[2] - q[1]) - (p[2] - p[1]) || q[2] - p[2] || p[0].localeCompare(q[0]));
    const cleared = ids.filter(r => (first[r] || 0) > 0 && !(now[r] > 0));
    const then = runs[0].errors + runs[0].warnings + runs[0].notes;
    trends.append(
      el("div", { class: "stats three" },
        el("div", { class: "card stat" }, el("span", { class: "label" }, `Findings on ${day(runs[0].ts)}`), el("span", { class: "fig" }, fmt(then))),
        el("div", { class: "card stat" }, el("span", { class: "label" }, "Findings now"), el("span", { class: "fig" }, fmt(total)), change(total, then, day(runs[0].ts))),
        el("div", { class: "card stat" }, el("span", { class: "label" }, "Rules cleared"), el("span", { class: "fig" }, fmt(cleared.length)),
          el("span", { class: "change mono" }, cleared.slice(0, 4).join(" ") || "none yet"))),
      el("div", { class: "card scroll", style: "margin-top:12px" }, el("table", {},
        el("tr", {}, el("th", {}, "Rule"), el("th", { class: "r" }, `On ${day(runs[0].ts)}`), el("th", { class: "r" }, "Now"), el("th", { class: "r" }, "Change")),
        ...rows.map(([r, a, b]) => el("tr", {},
          el("td", {}, el("button", { class: "tag", type: "button", onclick: () => pickRule(r) }, r)),
          el("td", { class: "r" }, fmt(a)), el("td", { class: "r" }, fmt(b)),
          el("td", { class: "r " + (b > a ? "crit-c" : b < a ? "good-c" : "muted") }, b === a ? "0" : `${b > a ? "+" : "−"}${fmt(Math.abs(b - a))}`))))));
  }

  // usage
  const cmds = [...(h.commands || [])].sort((a, b) => b.count - a.count).map(c => [c.name, c.count]);
  const withFixes = runs.filter(r => r.fixes > 0).reverse();
  const usage = el("section", { id: "usage" },
    el("div", { class: "head" }, el("h2", {}, "Your use of rosfix"), el("span", { class: "muted" }, `${cap(periodText(d.period))}, recorded on this computer only`)),
    el("div", { class: "stats" },
      el("div", { class: "card stat" }, el("span", { class: "label" }, "Commands run"), el("span", { class: "fig" }, fmt(h.runs_total))),
      el("div", { class: "card stat" }, el("span", { class: "label" }, "Workspaces scanned"), el("span", { class: "fig" }, fmt(h.workspaces))),
      el("div", { class: "card stat" }, el("span", { class: "label" }, "Fixes written"), el("span", { class: "fig" }, fmt(h.fixes_written))),
      el("div", { class: "card stat" }, el("span", { class: "label" }, "First run in this period"), el("span", { class: "fig", style: "font-size:20px;line-height:40px" }, h.first ? day(h.first) : "today"))),
    h.duration
      ? el("div", { class: "stats three", style: "margin-top:12px" },
          el("div", { class: "card stat" }, el("span", { class: "label" }, "Average analysis time"), el("span", { class: "fig" }, ms(h.duration.avg_ms)),
            el("span", { class: "change" }, `over ${count(h.duration.runs, "measured run", "measured runs")}`)),
          el("div", { class: "card stat" }, el("span", { class: "label" }, "Fastest"), el("span", { class: "fig" }, ms(h.duration.min_ms))),
          el("div", { class: "card stat" }, el("span", { class: "label" }, "Slowest"), el("span", { class: "fig" }, ms(h.duration.max_ms))))
      : el("div", { class: "card empty", style: "margin-top:12px" }, "No analysis times in this period: runs recorded before rosfix measured them have none"),
    el("div", { class: "split" },
      el("div", { class: "card pad" }, el("div", { class: "chart-head" }, el("h3", {}, "Fixes written here")),
        withFixes.length ? el("div", { class: "scroll" }, el("table", {}, el("tr", {}, el("th", {}, "When"), el("th", { class: "r" }, "Fixes")),
          ...withFixes.map(r => el("tr", {}, el("td", {}, date(r.ts)), el("td", { class: "r" }, fmt(r.fixes))))))
          : el("div", { class: "empty" }, "None yet. rosfix fix --write applies verified fixes")),
      el("div", { class: "card pad" }, el("div", { class: "chart-head" }, el("h3", {}, "Commands")),
        ranked(cmds, { wide: true, unit: "run", units: "runs" }))));

  // agents: the ones with findings first, idle ones folded away
  const agentCard = a => el("div", { class: "card agent" },
    el("div", { class: "h" }, el("h3", {}, a.id), el("span", { class: "state" + (a.state === "ran" ? " ran" : "") }, el("span", { class: "dot" }), a.state)),
    el("div", { class: "sec" }, a.title),
    Object.keys(a.findings).length ? el("div", { class: "tags" }, ...Object.entries(a.findings).map(([r, n]) =>
      el("button", { class: "tag", type: "button", title: `Show only ${r}`, onclick: () => pickRule(r) }, `${r} × ${n}`))) : null,
    a.checked.length ? el("div", { class: "muted" }, a.checked.join(", ")) : null);
  const busy = s.agents.filter(a => Object.keys(a.findings).length).sort((a, b) => a.id.localeCompare(b.id));
  const ran = s.agents.filter(a => !Object.keys(a.findings).length && a.state === "ran");
  const idle = s.agents.filter(a => !Object.keys(a.findings).length && a.state !== "ran");
  const agents = el("section", { id: "agents" },
    el("div", { class: "head" }, el("h2", {}, "Agents"), el("span", { class: "muted" }, "Analysis modules, each checks one area of the configuration")),
    el("div", { class: "agents" }, ...busy.map(agentCard), ...ran.map(agentCard)),
    idle.length ? el("details", { class: "idle" }, el("summary", {}, `${count(idle.length, "agent", "agents")} had nothing to check here`),
      el("div", { class: "agents", style: "margin-top:12px" }, ...idle.map(agentCard))) : null);

  const foot = el("footer", {},
    el("div", {}, `Generated by rosfix ${d.rosfix} on ${date(d.generated)}`),
    el("div", {}, fromWeb
      ? "Your data is in this page's address after the # sign. Browsers do not send that part to the website, so it was not uploaded"
      : "This page is a file on your computer. It makes no network requests"));

  app.replaceChildren(header, nav, el("main", {}, overview, findings, trends, usage, agents), foot);
  drawFindings();

  const links = [...nav.querySelectorAll("a")];
  const secs = sections.map(([id]) => document.getElementById(id));
  const mark = () => {
    let cur = secs[0].id;
    for (const e of secs) if (e.getBoundingClientRect().top <= 96) cur = e.id;
    if (window.innerHeight + window.scrollY >= document.body.scrollHeight - 2) cur = secs[secs.length - 1].id;
    links.forEach(l => l.classList.toggle("on", l.dataset.id === cur));
  };
  addEventListener("scroll", mark, { passive: true });
  mark();
}
function go(id) { document.getElementById(id).scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }); }

// The hosted copy reads its data from the URL after `#`. Opening another `--web` link in the
// same tab changes only that part, which does not reload the page: reload it here.
if (!document.getElementById("rosfix-data")) addEventListener("hashchange", () => location.reload());

load().then(d => {
  if (!d || !d.scan) {
    app.replaceChildren(el("div", { class: "error-box" }, el("h1", {}, "rosfix dashboard"),
      el("p", {}, "There is no data on this page yet"),
      el("p", {}, "Run rosfix dashboard in a ROS 2 workspace to open your results here, or rosfix dashboard --web to open them on this website. Your data stays in your browser")));
    return;
  }
  if (d.v !== 1) throw new Error(`this data has format ${d.v}, newer than this page; update rosfix or reload the page`);
  render(d);
}).catch(e => {
  app.replaceChildren(el("div", { class: "error-box" }, el("h1", {}, "rosfix dashboard"),
    el("p", {}, "The data could not be read: " + e.message),
    el("p", {}, "If you copied the address, check that everything after the # sign was copied")));
});
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_data_cannot_close_the_script() {
        let p = page(Some(r#"{"m":"</script><b>&"}"#));
        let escaped = "{\"m\":\"\\u003c/script\\u003e\\u003cb\\u003e\\u0026\"}";
        assert!(p.contains(escaped), "{p}");
        assert_eq!(p.matches("</script>").count(), 2);
    }

    #[test]
    fn template_has_no_data_and_no_external_requests() {
        let p = page(None);
        assert!(!p.contains("rosfix-data\">"));
        // The only URL is the SVG namespace, which is a name, not a request.
        assert_eq!(
            p.matches("http://").count(),
            p.matches("http://www.w3.org/2000/svg").count()
        );
        assert!(!p.contains("https://"));
        assert!(!p.contains("src="));
    }
}
