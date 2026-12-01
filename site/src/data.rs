//! Site data (catalog, releases, stats), the rosfix report format, and the small
//! amount of browser glue the pages need.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

/// Path prefix of the site (`/ros2-safety-lint` on GitHub Pages), set at build time.
pub const BASE: &str = match option_env!("SITE_BASE") {
    Some(b) => b,
    None => "",
};
pub const REPO: &str = "https://github.com/SohamWalam11/ros2-safety-lint";

// ------------------------------------------------------------------------- catalog

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Catalog {
    pub version: String,
    pub agents: Vec<AgentInfo>,
    pub rules: Vec<RuleInfo>,
    pub docs: Vec<DocTopic>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AgentInfo {
    pub id: String,
    pub title: String,
    pub rules: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RuleInfo {
    pub id: String,
    pub name: String,
    pub agent: String,
    pub severity: String,
    pub enabled: bool,
    pub summary: String,
    pub explanation: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DocTopic {
    pub name: String,
    pub about: String,
    pub markdown: String,
}

// ------------------------------------------------------------------------ releases

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Releases {
    pub versions: Vec<Version>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Version {
    pub version: String,
    pub date: String,
    #[serde(default)]
    pub yanked: bool,
    pub msrv: Option<String>,
    #[serde(default)]
    pub crates_io: bool,
    #[serde(default)]
    pub pypi: Vec<PyFile>,
    pub github: Option<GhRelease>,
    #[serde(default)]
    pub docker: Vec<String>,
    pub rules: Option<u32>,
    pub agents: Option<u32>,
    #[serde(default)]
    pub changes: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct PyFile {
    pub file: String,
    pub size: u64,
    pub kind: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct GhRelease {
    pub url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    pub url: String,
    pub sha256: Option<String>,
}

// --------------------------------------------------------------------------- stats

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Stats {
    pub performance: Performance,
    pub mutation: Mutation,
    pub ranker: Ranker,
    pub field: Field,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Performance {
    pub source: String,
    pub measured: String,
    pub method: String,
    pub repos: Vec<RepoRun>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RepoRun {
    pub name: String,
    pub files: u32,
    pub seconds: f64,
    pub ram_mb: f64,
    pub findings: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Mutation {
    pub source: String,
    pub repos: u32,
    pub note: String,
    pub rows: Vec<MutationRow>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct MutationRow {
    pub mutation: String,
    pub rule: String,
    pub injected: u32,
    pub detected: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Ranker {
    pub source: String,
    pub weights: u32,
    pub size: String,
    pub held_out: RankerEval,
    pub folds: RankerEval,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct RankerEval {
    pub cases: u32,
    pub learned_correct_pct: f64,
    pub lexical_correct_pct: f64,
    pub learned_wrong: u32,
    pub lexical_wrong: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Field {
    pub source: String,
    pub repos: u32,
    pub distro: String,
    pub runs: Vec<FieldRun>,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FieldRun {
    pub date: String,
    pub findings: u32,
}

// ------------------------------------------------------------ rosfix JSON report

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Report {
    pub diagnostics: Vec<Diag>,
    #[serde(default)]
    pub agents: Vec<AgentRun>,
    pub tool: Tool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Tool {
    pub version: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct AgentRun {
    pub id: String,
    pub title: String,
    pub ran: bool,
    pub diagnostics: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Diag {
    pub rule: String,
    pub name: String,
    pub severity: String,
    pub message: String,
    pub help: Option<String>,
    pub location: Loc,
    pub fix: Option<Fix>,
    #[serde(default)]
    pub related: Vec<Related>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Loc {
    pub file: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Related {
    pub message: String,
    pub location: Loc,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Fix {
    pub description: String,
    pub safety: String,
    pub edits: Vec<FixEdit>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FixEdit {
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
    pub replacement: String,
}

/// What the playground worker sends back.
#[derive(Clone, Debug, Deserialize)]
pub struct RunResult {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub ms: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WsFile {
    pub path: String,
    pub text: String,
}

// ------------------------------------------------------------------- loading data

pub type Loaded<T> = RwSignal<Option<Result<T, String>>>;

/// Site data, loaded once and shared by every page.
#[derive(Clone, Copy)]
pub struct SiteData {
    pub catalog: Loaded<Catalog>,
    pub releases: Loaded<Releases>,
    pub stats: Loaded<Stats>,
}

impl SiteData {
    pub fn load() -> SiteData {
        let d = SiteData {
            catalog: RwSignal::new(None),
            releases: RwSignal::new(None),
            stats: RwSignal::new(None),
        };
        load_json("data/catalog.json", d.catalog);
        load_json("data/releases.json", d.releases);
        load_json("data/stats.json", d.stats);
        d
    }
}

fn load_json<T: for<'de> Deserialize<'de> + Send + Sync + 'static>(
    url: &'static str,
    into: Loaded<T>,
) {
    leptos::task::spawn_local(async move {
        let r = match fetch_text(url).await {
            Ok(t) => serde_json::from_str::<T>(&t.as_string().unwrap_or_default())
                .map_err(|e| format!("{url}: {e}")),
            Err(e) => Err(js_error(e)),
        };
        into.set(Some(r));
    });
}

pub fn use_data() -> SiteData {
    expect_context::<SiteData>()
}

pub fn js_error(e: JsValue) -> String {
    e.as_string()
        .or_else(|| {
            js_sys::Reflect::get(&e, &"message".into())
                .ok()
                .and_then(|m| m.as_string())
        })
        .unwrap_or_else(|| "unknown error".into())
}

// ------------------------------------------------------------------------- glue

#[wasm_bindgen(inline_js = r#"
let worker = null, seq = 0;
const pending = new Map();
function failAll(msg) {
  for (const done of pending.values()) done(JSON.stringify({ code: -1, stdout: '', stderr: msg, ms: 0 }));
  pending.clear();
  worker = null;
}
export async function fetch_text(url) {
  const r = await fetch(url);
  if (!r.ok) throw new Error(url + ': HTTP ' + r.status);
  return await r.text();
}
export function run_rosfix(req) {
  if (!worker) {
    worker = new Worker(new URL('worker.js', document.baseURI), { type: 'module' });
    worker.onmessage = (e) => { const done = pending.get(e.data.id); pending.delete(e.data.id); if (done) done(e.data.res); };
    worker.onerror = (e) => failAll('the analysis worker failed: ' + (e.message || 'unknown error'));
  }
  const id = ++seq;
  return new Promise((resolve) => { pending.set(id, resolve); worker.postMessage({ id, req }); });
}
export function copy_text(t) {
  if (navigator.clipboard) navigator.clipboard.writeText(t).catch(() => {});
}
export function user_platform() {
  const ua = (navigator.userAgent || '').toLowerCase();
  const p = ((navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '').toLowerCase();
  if (p.includes('win') || ua.includes('windows')) return 'windows';
  if (p.includes('mac') || ua.includes('mac os')) return 'macos';
  if (ua.includes('aarch64') || ua.includes('arm64')) return 'linux-arm';
  if (p.includes('linux') || ua.includes('linux')) return 'linux';
  return '';
}
const TEXT_EXT = /\.(py|ya?ml|xml|launch|xacro|urdf|sdf|world|txt|cfg|toml|json|rviz|msg|srv|action|repos|ini|pem)$/i;
const SKIP_DIR = /(^|\/)(\.git|build|install|log|node_modules|__pycache__|\.venv)(\/|$)/;
export function pick_folder() {
  return new Promise((resolve) => {
    const input = document.createElement('input');
    input.type = 'file';
    input.multiple = true;
    input.webkitdirectory = true;
    input.onchange = async () => {
      const out = [];
      for (const f of input.files) {
        const path = f.webkitRelativePath || f.name;
        if (SKIP_DIR.test(path) || !(TEXT_EXT.test(path) || /(^|\/)(CMakeLists\.txt|package\.xml|setup\.py|setup\.cfg)$/.test(path))) continue;
        if (f.size > 1048576 || out.length >= 2000) continue;
        out.push({ path, text: await f.text() });
      }
      resolve(JSON.stringify(out));
    };
    input.click();
  });
}
export function encode_share(s) {
  const bytes = new TextEncoder().encode(s);
  let bin = '';
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}
export function decode_share(s) {
  try {
    const bin = atob(s.replace(/-/g, '+').replace(/_/g, '/'));
    return new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0)));
  } catch (e) { return ''; }
}
export function location_hash() { return location.hash || ''; }
export function set_location_hash(h) { history.replaceState(null, '', h ? '#' + h : location.pathname + location.search); }
export function page_url() { return location.href.split('#')[0]; }
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn fetch_text(url: &str) -> Result<JsValue, JsValue>;
    fn run_rosfix(req: &str) -> js_sys::Promise;
    pub fn copy_text(text: &str);
    pub fn user_platform() -> String;
    fn pick_folder() -> js_sys::Promise;
    pub fn encode_share(s: &str) -> String;
    pub fn decode_share(s: &str) -> String;
    pub fn location_hash() -> String;
    pub fn set_location_hash(h: &str);
    pub fn page_url() -> String;
}

/// Runs the rosfix CLI in the worker with these files mounted at `/ws`.
pub async fn run_in_browser(files: &[WsFile], args: &[String]) -> Result<RunResult, String> {
    #[derive(Serialize)]
    struct Req<'a> {
        files: &'a [WsFile],
        args: &'a [String],
    }
    let req = serde_json::to_string(&Req { files, args }).map_err(|e| e.to_string())?;
    let out = wasm_bindgen_futures::JsFuture::from(run_rosfix(&req))
        .await
        .map_err(js_error)?;
    serde_json::from_str(&out.as_string().unwrap_or_default()).map_err(|e| e.to_string())
}

/// Lets the user choose a folder; returns its ROS-relevant text files.
pub async fn choose_folder() -> Vec<WsFile> {
    match wasm_bindgen_futures::JsFuture::from(pick_folder()).await {
        Ok(v) => serde_json::from_str(&v.as_string().unwrap_or_default()).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

// ------------------------------------------------------------------------ helpers

pub fn human_size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.0} KB", b as f64 / (1u64 << 10) as f64),
        b => format!("{b} B"),
    }
}

/// Splits text on backticks into (is_code, piece) for inline code rendering.
pub fn code_spans(s: &str) -> Vec<(bool, String)> {
    s.split('`')
        .enumerate()
        .filter(|(_, p)| !p.is_empty())
        .map(|(i, p)| (i % 2 == 1, p.to_string()))
        .collect()
}

pub fn render_inline(s: &str) -> impl IntoView {
    code_spans(s)
        .into_iter()
        .map(|(code, p)| {
            if code {
                view! { <code>{p}</code> }.into_any()
            } else {
                view! { <span>{p}</span> }.into_any()
            }
        })
        .collect_view()
}

/// Shows a loading line, an error, or the view built from loaded data.
pub fn loaded<T, V, F>(sig: Loaded<T>, f: F) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
    V: IntoView + 'static,
    F: Fn(T) -> V + Send + Sync + 'static,
{
    move || match sig.get() {
        None => view! { <p class="muted">"Loading…"</p> }.into_any(),
        Some(Err(e)) => view! { <p class="error-box">"Could not load data: " {e}</p> }.into_any(),
        Some(Ok(v)) => f(v).into_any(),
    }
}

#[component]
pub fn CopyLine(#[prop(into)] text: String) -> impl IntoView {
    let copied = RwSignal::new(false);
    let t = text.clone();
    view! {
        <div class="copy-line">
            <code>{text}</code>
            <button
                class="copy-btn"
                aria-label="Copy command"
                on:click=move |_| {
                    copy_text(&t);
                    copied.set(true);
                }
            >
                {move || if copied.get() { "Copied" } else { "Copy" }}
            </button>
        </div>
    }
}
