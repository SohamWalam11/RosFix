//! `rosfix dashboard`: one page with the user's rosfix history and the current scan.
//!
//! The page is static HTML that renders a JSON payload in the browser. The payload comes from
//! an embedded `<script type="application/json" id="rosfix-data">` (the local file written by
//! `rosfix dashboard`) or, when that is absent, from `location.hash` as
//! `#v1=<base64url(zlib(JSON))>` (the hosted copy, see `crate::dashboard_web`). A URL fragment
//! is never sent to the server. The page makes no network requests of its own.
//!
//! The page itself is the dashboard web app in `dashboard-ui/`, compiled to WebAssembly and
//! inlined (see [`shell`]); the terminal version is `crate::tui`.

use crate::engine::Analysis;
use crate::history::{Entry, Scan};
use crate::status::{State, Status};
use serde_json::{Value, json};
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
    shell(
        "rosfix dashboard",
        "Reading your rosfix results",
        data,
        &USER,
    )
}

/// A compiled build of the dashboard web app (`dashboard-ui/`, Leptos with rust-ui components
/// and Tailwind), made by `scripts/build_dashboard.sh`: the wasm-bindgen glue, the stylesheet
/// and the gzip-compressed WebAssembly module.
struct Bundle {
    js: &'static str,
    css: &'static str,
    wasm_gz: &'static [u8],
}

const USER: Bundle = Bundle {
    js: include_str!("../assets/dashboard/user/app.js"),
    css: include_str!("../assets/dashboard/user/app.css"),
    wasm_gz: include_bytes!("../assets/dashboard/user/app.wasm.gz"),
};

/// Starts the app from the page itself: the module and the glue travel as base64 text, the
/// browser inflates the module (`DecompressionStream`) and imports the glue from a blob URL.
/// Nothing is fetched from a server, so the page works as a local file and offline.
const LOADER: &str = r#"
const bytes = id => {
  const s = document.getElementById(id).textContent.trim().replace(/-/g, "+").replace(/_/g, "/");
  return Uint8Array.from(atob(s + "===".slice((s.length + 3) % 4)), c => c.charCodeAt(0));
};
try {
  const stream = new Blob([bytes("rosfix-wasm")]).stream().pipeThrough(new DecompressionStream("gzip"));
  const wasm = await new Response(stream).arrayBuffer();
  const url = URL.createObjectURL(new Blob([bytes("rosfix-glue")], { type: "text/javascript" }));
  const glue = await import(url);
  URL.revokeObjectURL(url);
  await glue.default({ module_or_path: wasm });
} catch (e) {
  const app = document.getElementById("app");
  app.textContent = "";
  const p = document.createElement("p");
  p.className = "failed";
  p.textContent = "This browser could not start the dashboard (" + e.message + "). It needs WebAssembly and a browser from 2023 or later.";
  app.append(p);
}
"#;

/// The page around a bundle: the stylesheet, the data (if any), the app as base64 text and the
/// loader. `data` is escaped so it cannot end its `<script>` element.
fn shell(title: &str, waiting: &str, data: Option<&str>, b: &Bundle) -> String {
    // Inside <script>, `<` could end the element; `<` is the same JSON string.
    let embedded = data.map_or(String::new(), |d| {
        format!(
            "<script type=\"application/json\" id=\"rosfix-data\">{}</script>\n",
            d.replace('<', "\\u003c")
                .replace('>', "\\u003e")
                .replace('&', "\\u0026")
        )
    });
    let b64 = crate::dashboard_web::base64url;
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <meta name=\"color-scheme\" content=\"light dark\">\n\
         <link rel=\"icon\" href=\"data:,\">\n\
         <title>{title}</title>\n<style>{css}\n\
         .failed{{max-width:40rem;margin:4rem auto;padding:0 1rem;font:16px/1.5 system-ui,sans-serif}}</style>\n\
         </head>\n<body>\n\
         <div id=\"app\"><p class=\"failed\">{waiting}</p></div>\n\
         <noscript><p class=\"failed\">The dashboard needs JavaScript.</p></noscript>\n\
         {embedded}\
         <script type=\"text/plain\" id=\"rosfix-glue\">{glue}</script>\n\
         <script type=\"text/plain\" id=\"rosfix-wasm\">{wasm}</script>\n\
         <script type=\"module\">{LOADER}</script>\n</body></html>\n",
        css = b.css,
        glue = b64(b.js.as_bytes()),
        wasm = b64(b.wasm_gz),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_data_cannot_close_the_script() {
        let p = page(Some(r#"{"m":"</script><b>&"}"#));
        let escaped = "{\"m\":\"\\u003c/script\\u003e\\u003cb\\u003e\\u0026\"}";
        assert!(p.contains(escaped), "{p}");
        // data, glue, module and loader
        assert_eq!(p.matches("</script>").count(), 4);
    }

    /// The bundle travels as text inside the page: it must name no server and must not be
    /// able to end its own element.
    fn assert_self_contained(b: &Bundle) {
        for text in [b.js, b.css, LOADER] {
            assert!(!text.contains("https://") && !text.contains("http://"));
        }
        assert!(!b.css.to_ascii_lowercase().contains("</style"));
        assert_eq!(&b.wasm_gz[..2], &[0x1f, 0x8b], "gzip magic");
    }

    #[test]
    fn template_has_no_data_and_no_external_requests() {
        assert_self_contained(&USER);
        let p = page(None);
        assert!(!p.contains("rosfix-data\">"));
        assert!(!p.contains("http://") && !p.contains("https://"));
        assert!(!p.contains("src="));
    }
}
