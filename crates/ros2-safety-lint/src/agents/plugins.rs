//! WebAssembly rule plugins: `[[plugins]]` in rosfix.toml (feature `plugins`).
//!
//! Each plugin is a `wasm32-wasip1` command run in a [hostbound] sandbox: no files, no
//! network, no environment, and limits on fuel, wall-clock time, memory and output. rosfix
//! sends the workspace files as JSON on stdin and reads findings as JSON from stdout; the
//! protocol is documented in docs/PLUGINS.md. Findings become W001 diagnostics; anything
//! that stops a plugin from finishing becomes a W002 diagnostic on the plugin's entry in
//! rosfix.toml. A plugin may also declare rule metadata, attach related locations,
//! propose fixes (verified like rosfix's own, and applied only when the entry sets
//! `allow_fixes`) and write log lines (W003, off by default).
//!
//! [hostbound]: https://crates.io/crates/hostbound

use super::{ALL_INPUTS, Agent, Context};
use crate::diag::Diagnostic;
use crate::workspace::FileKind;

/// Version of the stdin/stdout protocol (the `protocol` field of the input).
pub const PROTOCOL: u32 = 1;

/// For a W001 finding, the plugin name and the plugin's own rule id, taken from the
/// `plugin/rule: message` form the runner writes (both parts are validated to
/// `A-Z a-z 0-9 _ - .`, so the separators are unambiguous).
pub fn origin(d: &Diagnostic) -> Option<(&str, &str)> {
    if d.rule != "W001" {
        return None;
    }
    let (head, _) = d.message.split_once(": ")?;
    head.split_once('/')
}

/// What ran for one plugin in the latest analysis: the exact module and limits, for
/// reports that must show where a finding came from (SARIF `sandbox` properties).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Provenance {
    /// The entry's `path`.
    pub path: String,
    /// SHA-256 of the WebAssembly that ran: the plugin module, or for a `.py` plugin the
    /// Python runtime.
    pub module_sha256: String,
    /// For a `.py` plugin, SHA-256 of the script.
    pub script_sha256: Option<String>,
    /// The entry sets `sha256`, and what it covers matched.
    pub pinned: bool,
    /// A WASI 0.2 component (else a WASI preview 1 module).
    pub component: bool,
    pub fuel: u64,
    pub timeout_ms: u64,
    pub memory_bytes: u64,
    /// The findings were reused from an earlier identical run.
    pub cached: bool,
}

type ProvenanceMap = std::collections::HashMap<(std::path::PathBuf, String), Provenance>;

fn provenances() -> &'static std::sync::Mutex<ProvenanceMap> {
    static P: std::sync::OnceLock<std::sync::Mutex<ProvenanceMap>> = std::sync::OnceLock::new();
    P.get_or_init(Default::default)
}

/// The provenance of the latest successful run of the plugin `name` in the workspace at
/// `root`.
pub fn provenance(root: &std::path::Path, name: &str) -> Option<Provenance> {
    provenances()
        .lock()
        .ok()?
        .get(&(root.to_path_buf(), name.to_string()))
        .cloned()
}

pub struct PluginsAgent;

impl Agent for PluginsAgent {
    fn id(&self) -> &'static str {
        "plugins"
    }
    fn title(&self) -> &'static str {
        "WebAssembly rule plugins"
    }
    fn inputs(&self) -> &'static [FileKind] {
        ALL_INPUTS
    }
    fn always_rerun(&self) -> bool {
        // A rebuilt `.wasm` changes the findings without changing any workspace file.
        true
    }
    fn relevant(&self, cx: &Context) -> bool {
        !cx.config.plugins.is_empty()
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        #[cfg(feature = "plugins")]
        runner::run_all(cx, out);
        // Without the feature, a config listing plugins is rejected when it is loaded.
        #[cfg(not(feature = "plugins"))]
        let _ = (cx, out);
    }
}

#[cfg(feature = "plugins")]
pub use runner::{DeclaredRule, RunStats, audit, input_json, precompile, run_with_stats};

#[cfg(feature = "plugins")]
mod runner {
    use super::PROTOCOL;
    use crate::agents::Context;
    use crate::config::{PluginSpec, RuleSetting};
    use crate::diag::{Diagnostic, Fix, FixSafety, Related, TextEdit};
    use crate::rules::Severity;
    use crate::source::{FileId, Loc};
    use hostbound::{GuestComponent, GuestModule, Outcome, Policy, Sandbox};
    use serde::{Deserialize, Serialize};
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, OnceLock};

    const MIB: u64 = 1024 * 1024;
    /// Limits for a plugin that sets none in rosfix.toml.
    const DEFAULT_FUEL: u64 = 2_000_000_000;
    const DEFAULT_TIMEOUT_MS: u64 = 10_000;
    const DEFAULT_MEMORY_MB: u64 = 256;
    /// Output bounds: enough for `MAX_FINDINGS` findings with long messages.
    const STDOUT_LIMIT: usize = 4 * 1024 * 1024;
    const STDERR_LIMIT: usize = 64 * 1024;
    const MAX_FINDINGS: usize = 1000;
    const MAX_MESSAGE_CHARS: usize = 2000;
    const MAX_RULE_CHARS: usize = 64;
    const MAX_RELATED: usize = 10;
    const MAX_EDITS: usize = 100;
    const MAX_EDIT_TEXT: usize = 64 * 1024;
    const MAX_RULES: usize = 200;
    const MAX_LOG_LINES: usize = 100;
    const MAX_LOG_CHARS: usize = 500;
    /// Plugins come from the workspace's own configuration; components that embed an
    /// interpreter (componentize-py: about 19 MiB) need more than hostbound's 16 MiB default.
    const MAX_MODULE_BYTES: usize = 64 * 1024 * 1024;

    #[derive(Serialize)]
    struct Input<'a> {
        protocol: u32,
        plugin: &'a str,
        /// The rosfix version, so a plugin can tell which optional fields to expect.
        rosfix: &'static str,
        options: serde_json::Value,
        files: Vec<InputFile<'a>>,
        graph: graph::Graph,
        #[serde(skip_serializing_if = "Option::is_none")]
        params: Option<Vec<graph::ParamFile>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        manifests: Option<Vec<graph::Manifest>>,
        /// For a `.py` plugin: the rule file the Python runtime runs.
        #[serde(skip_serializing_if = "Option::is_none")]
        script: Option<Script>,
    }

    #[derive(Serialize)]
    struct Script {
        path: String,
        source: String,
    }

    #[derive(Serialize)]
    struct InputFile<'a> {
        path: &'a str,
        kind: &'static str,
        text: &'a str,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Output {
        findings: Vec<Finding>,
        #[serde(default)]
        rules: Vec<RuleInfo>,
        #[serde(default)]
        log: Vec<String>,
    }

    /// Metadata a plugin declares for one of its rules.
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RuleInfo {
        id: String,
        summary: String,
        #[serde(default)]
        severity: Option<String>,
        #[serde(default)]
        url: Option<String>,
    }

    /// A rule as validated: default severity and documentation link.
    struct RuleMeta {
        summary: String,
        severity: Option<Severity>,
        url: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RelatedIn {
        path: String,
        #[serde(default)]
        line: Option<usize>,
        #[serde(default)]
        column: Option<usize>,
        message: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct FixIn {
        description: String,
        edits: Vec<EditIn>,
    }

    /// Replace the text from (line, column) up to, not including, (end_line, end_column).
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct EditIn {
        path: String,
        line: usize,
        column: usize,
        end_line: usize,
        end_column: usize,
        text: String,
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Finding {
        path: String,
        #[serde(default)]
        line: Option<usize>,
        #[serde(default)]
        column: Option<usize>,
        rule: String,
        message: String,
        #[serde(default)]
        severity: Option<String>,
        #[serde(default)]
        help: Option<String>,
        #[serde(default)]
        related: Vec<RelatedIn>,
        #[serde(default)]
        fix: Option<FixIn>,
    }

    /// A compiled plugin, reused while its bytes and limits are unchanged (one entry per
    /// configured plugin path, so the cache cannot grow beyond the configuration).
    struct Loaded {
        bytes: Vec<u8>,
        policy: Policy,
        sandbox: Sandbox,
        guest: Guest,
    }

    /// A WASI preview 1 command module (`wasm32-wasip1`) or a WASI 0.2 command
    /// component (`wasm32-wasip2`, componentize-py, ...).
    enum Guest {
        Module(GuestModule),
        Component(GuestComponent),
    }

    /// Component binaries carry layer 1 in the header's version field.
    fn is_component(bytes: &[u8]) -> bool {
        bytes.get(6..8) == Some(&[1, 0])
    }

    fn cache() -> &'static Mutex<HashMap<PathBuf, Arc<Loaded>>> {
        static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Loaded>>>> = OnceLock::new();
        CACHE.get_or_init(Default::default)
    }

    /// Default limits for components that embed an interpreter (componentize-py, the
    /// Python runtime): CPython needs about ten times the fuel of a Rust plugin.
    const COMPONENT_FUEL: u64 = 20_000_000_000;
    const COMPONENT_TIMEOUT_MS: u64 = 60_000;

    fn policy(spec: &PluginSpec, component: bool) -> Policy {
        let (fuel, timeout) = if component {
            (COMPONENT_FUEL, COMPONENT_TIMEOUT_MS)
        } else {
            (DEFAULT_FUEL, DEFAULT_TIMEOUT_MS)
        };
        let mut p = Policy {
            fuel: spec.fuel.unwrap_or(fuel),
            timeout_ms: spec.timeout_ms.unwrap_or(timeout),
            memory_budget_bytes: spec.memory_mb.unwrap_or(DEFAULT_MEMORY_MB) * MIB,
            stdout_limit_bytes: STDOUT_LIMIT,
            stderr_limit_bytes: STDERR_LIMIT,
            max_module_bytes: MAX_MODULE_BYTES,
            // One-shot CLI runs would otherwise recompile every plugin each time
            // (about 9 s for a componentize-py plugin). Wasmtime's cache lives
            // in the user's cache directory, outside the workspace, so a
            // workspace cannot plant compiled code.
            compile_cache: true,
            ..Policy::default()
        };
        // stdio, clocks and randomness only: no preopened directories, no environment.
        p.enable_wasi().args = vec![spec.name.clone()];
        p
    }

    /// Compiles the module at `path` with default limits, which fills Wasmtime's on-disk
    /// compilation cache: the first analysis that runs it then loads compiled code. Used
    /// for the Python runtime by `rosfix plugin install-runtime`.
    pub fn precompile(path: &std::path::Path) -> Result<std::time::Duration, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let policy = policy(&unconfigured(path), is_component(&bytes));
        let started = std::time::Instant::now();
        load(path.to_path_buf(), bytes, policy)?;
        Ok(started.elapsed())
    }

    /// Runs the hostile-guest suite (`wasm-hostile`: endless loops, memory and stack
    /// bombs, denied imports, ...) in the sandbox rosfix gives plugin modules, with the
    /// limits of `spec` or the defaults: proof that this build contains them.
    pub fn audit(spec: Option<&PluginSpec>) -> Result<hostbound::hostile::AuditReport, String> {
        let default = unconfigured(std::path::Path::new("audit"));
        let policy = policy(spec.unwrap_or(&default), false);
        let sandbox: Sandbox = Sandbox::new(policy).map_err(|e| e.to_string())?;
        Ok(hostbound::hostile::audit(&sandbox, || ()))
    }

    /// A plugin entry with every setting at its default.
    fn unconfigured(path: &std::path::Path) -> PluginSpec {
        PluginSpec {
            name: "rosfix".into(),
            path: path.display().to_string(),
            kinds: Vec::new(),
            fuel: None,
            timeout_ms: None,
            memory_mb: None,
            sha256: None,
            options_json: "{}".into(),
            include_params: false,
            include_manifests: false,
            rule_settings: Vec::new(),
            allow_fixes: false,
            runtime: None,
            cache: true,
        }
    }

    fn load(path: PathBuf, bytes: Vec<u8>, policy: Policy) -> Result<Arc<Loaded>, String> {
        if let Some(hit) = cache()
            .lock()
            .ok()
            .and_then(|c| c.get(&path).cloned())
            .filter(|l| l.bytes == bytes && l.policy == policy)
        {
            return Ok(hit);
        }
        let sandbox: Sandbox = Sandbox::new(policy.clone()).map_err(|e| e.to_string())?;
        let guest = if is_component(&bytes) {
            Guest::Component(
                sandbox
                    .compile_component(&bytes)
                    .map_err(|e| e.to_string())?,
            )
        } else {
            Guest::Module(sandbox.compile(&bytes).map_err(|e| e.to_string())?)
        };
        let loaded = Arc::new(Loaded {
            bytes,
            policy,
            sandbox,
            guest,
        });
        if let Ok(mut c) = cache().lock() {
            c.insert(path, Arc::clone(&loaded));
        }
        Ok(loaded)
    }

    pub(super) fn run_all(cx: &Context, out: &mut Vec<Diagnostic>) {
        let Some(anchor) = cx.ix.plugin_config_file(cx.config) else {
            return;
        };
        let specs = &cx.config.plugins;
        // Plugins are independent and sandboxed, so they run on parallel threads. Each
        // can use up to its memory limit, so there are at most `MAX_PARALLEL` at once.
        let workers = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .min(MAX_PARALLEL)
            .min(specs.len());
        if workers <= 1 {
            for spec in specs {
                run_one(cx, anchor, spec, spec.cache, out);
            }
            return;
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut results: Vec<(usize, Vec<Diagnostic>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..workers)
                .map(|_| {
                    scope.spawn(|| {
                        let mut done = Vec::new();
                        loop {
                            let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(spec) = specs.get(i) else { break };
                            let mut diags = Vec::new();
                            run_one(cx, anchor, spec, spec.cache, &mut diags);
                            done.push((i, diags));
                        }
                        done
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        // Findings in configuration order, whichever plugin finished first.
        results.sort_by_key(|(i, _)| *i);
        out.extend(results.into_iter().flat_map(|(_, d)| d));
    }

    /// Most plugins run at once (see `run_all`).
    const MAX_PARALLEL: usize = 4;

    /// The plugin's `path = "…"` value in rosfix.toml, or the file start.
    fn entry_loc(cx: &Context, anchor: FileId, spec: &PluginSpec) -> Loc {
        let text = &cx.ix.file(anchor).text;
        match text.find(&format!("\"{}\"", spec.path)) {
            Some(i) => Loc::new(anchor, i + 1, i + 1 + spec.path.len()),
            None => Loc::new(anchor, 0, 0),
        }
    }

    /// A W002 finding on the plugin's entry in rosfix.toml.
    fn failed(loc: Loc, name: &str, message: String, help: Option<String>) -> Diagnostic {
        let d = Diagnostic::new("W002", loc, format!("plugin `{name}`: {message}"));
        match help {
            Some(h) => d.help(h),
            None => d,
        }
    }

    fn run_one(
        cx: &Context,
        anchor: FileId,
        spec: &PluginSpec,
        use_cache: bool,
        out: &mut Vec<Diagnostic>,
    ) -> Option<RunStats> {
        match run_plugin(cx, anchor, spec, use_cache, out) {
            Ok(stats) => Some(stats),
            Err(d) => {
                out.push(*d);
                None
            }
        }
    }

    /// One of a plugin's declared rules.
    #[derive(Debug, Clone)]
    pub struct DeclaredRule {
        pub id: String,
        pub summary: String,
        pub severity: Option<Severity>,
        pub url: Option<String>,
    }

    /// What one run of a plugin used and declared (`rosfix plugin list`, `profile`).
    #[derive(Debug, Clone, Default)]
    pub struct RunStats {
        pub fuel_used: u64,
        pub fuel_limit: u64,
        /// Time in the sandbox: instantiation and execution.
        pub elapsed_ms: u128,
        pub findings: usize,
        pub rules: Vec<DeclaredRule>,
        /// Time to build and encode the input (launch graph, files).
        pub prepare_ms: u128,
        /// Time to compile the module, or to find it compiled.
        pub load_ms: u128,
        /// Time to check and convert the output into findings.
        pub report_ms: u128,
        pub input_bytes: usize,
        pub output_bytes: usize,
        /// Highest memory in use (linear memory, tables, host charges), and the limit.
        pub peak_memory: u64,
        pub memory_limit: u64,
        pub timeout_ms: u64,
        /// The output was reused from an earlier run (`load_ms` and `elapsed_ms` are 0;
        /// fuel and memory are the earlier run's).
        pub cached: bool,
    }

    /// Runs one configured plugin on its own, never from the result cache: its
    /// diagnostics, and its stats when it finished.
    pub fn run_with_stats(cx: &Context, spec: &PluginSpec) -> (Vec<Diagnostic>, Option<RunStats>) {
        let mut out = Vec::new();
        let stats = cx
            .ix
            .plugin_config_file(cx.config)
            .and_then(|anchor| run_one(cx, anchor, spec, false, &mut out));
        (out, stats)
    }

    /// The part of a finished run the rest of the pipeline needs; what the result cache
    /// keeps.
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    struct Ran {
        stdout: String,
        fuel: u64,
        peak_memory: u64,
    }

    /// Output of earlier successful runs, by [`result_key`]: in memory for this process
    /// (`rosfix lsp` re-analyses often), and on disk under the cache directory so a CLI
    /// run reuses the previous one's.
    mod results {
        use super::Ran;
        use std::collections::HashMap;
        use std::path::PathBuf;
        use std::sync::{Mutex, OnceLock};

        /// Entries kept on disk; the oldest are removed past this.
        const MAX_FILES: usize = 512;

        fn memory() -> &'static Mutex<HashMap<String, Ran>> {
            static M: OnceLock<Mutex<HashMap<String, Ran>>> = OnceLock::new();
            M.get_or_init(Default::default)
        }

        fn dir() -> Option<PathBuf> {
            crate::pack::cache_root().map(|r| r.join("plugin-results"))
        }

        pub(super) fn get(key: &str) -> Option<Ran> {
            if let Some(hit) = memory().lock().ok()?.get(key).cloned() {
                return Some(hit);
            }
            let text = std::fs::read_to_string(dir()?.join(format!("{key}.json"))).ok()?;
            let ran: Ran = serde_json::from_str(&text).ok()?;
            memory().lock().ok()?.insert(key.to_string(), ran.clone());
            Some(ran)
        }

        pub(super) fn put(key: &str, ran: &Ran) {
            if let Ok(mut m) = memory().lock() {
                // Bounded like the disk cache: a long LSP session sees many inputs.
                if m.len() >= MAX_FILES {
                    m.clear();
                }
                m.insert(key.to_string(), ran.clone());
            }
            // The disk cache is best effort: a failure only costs a rerun.
            let Some(dir) = dir() else { return };
            if std::fs::create_dir_all(&dir).is_err() {
                return;
            }
            let Ok(text) = serde_json::to_string(ran) else {
                return;
            };
            let part = dir.join(format!(".{key}.part"));
            if std::fs::write(&part, text).is_ok() {
                let _ = std::fs::rename(&part, dir.join(format!("{key}.json")));
            }
            prune(&dir);
        }

        fn prune(dir: &std::path::Path) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            let mut files: Vec<_> = entries
                .filter_map(Result::ok)
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                .collect();
            if files.len() <= MAX_FILES {
                return;
            }
            files.sort();
            for (_, p) in &files[..files.len() - MAX_FILES] {
                let _ = std::fs::remove_file(p);
            }
        }
    }

    /// Everything a plugin's output depends on: the module (its SHA-256; for a `.py`, the
    /// runtime's, as the script is part of the input), the input, and the limits.
    fn result_key(module: &[u8], input: &[u8], policy: &Policy) -> String {
        let mut bytes = Vec::with_capacity(module.len() + input.len() + 64);
        for part in [module, input] {
            bytes.extend_from_slice(&(part.len() as u64).to_le_bytes());
            bytes.extend_from_slice(part);
        }
        for n in [policy.fuel, policy.timeout_ms, policy.memory_budget_bytes] {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        bytes.extend_from_slice(env!("CARGO_PKG_VERSION").as_bytes());
        sha256_hex(&bytes)
    }

    /// The input JSON rosfix sends `spec` on this workspace, pretty-printed.
    pub fn input_json(cx: &Context, spec: &PluginSpec) -> Result<String, String> {
        let anchor = cx.ix.plugin_config_file(cx.config);
        let (input, _) = prepare(cx, anchor, spec)?;
        serde_json::to_string_pretty(&input).map_err(|e| e.to_string())
    }

    /// The input for `spec`, and the files it may report on.
    fn prepare<'a>(
        cx: &'a Context,
        anchor: Option<FileId>,
        spec: &'a PluginSpec,
    ) -> Result<(Input<'a>, HashSet<FileId>), String> {
        let ix = cx.ix;
        let mut given = HashSet::new();
        let mut files = Vec::new();
        for (id, f) in ix.sources.files.iter().enumerate() {
            let kind = ix.kinds[id];
            if Some(id) == anchor
                || ix.external_files.contains(&id)
                || (!spec.kinds.is_empty() && !spec.kinds.contains(&kind))
            {
                continue;
            }
            given.insert(id);
            files.push(InputFile {
                path: &f.rel_path,
                kind: kind.as_str(),
                text: &f.text,
            });
        }
        // A plugin may also report where the graph it was sent points, even when
        // `kinds` left those files' text out.
        let graph = graph::build(cx);
        let params = spec.include_params.then(|| graph::params(cx));
        let manifests = spec.include_manifests.then(|| graph::manifests(cx));
        let extra_paths = params
            .iter()
            .flatten()
            .flat_map(graph::ParamFile::paths)
            .chain(manifests.iter().flatten().flat_map(graph::Manifest::paths));
        for p in graph.paths().chain(extra_paths) {
            if let Some(id) = ix.sources.find_by_rel(p)
                && Some(id) != anchor
                && !ix.external_files.contains(&id)
            {
                given.insert(id);
            }
        }
        let options = serde_json::from_str(&spec.options_json).unwrap_or_default();
        let script = if spec.is_script() {
            let source = std::fs::read_to_string(ix.root.join(&spec.path))
                .map_err(|e| format!("cannot read `{}`: {e}", spec.path))?;
            Some(Script {
                path: spec.path.clone(),
                source,
            })
        } else {
            None
        };
        Ok((
            Input {
                protocol: PROTOCOL,
                plugin: &spec.name,
                rosfix: env!("CARGO_PKG_VERSION"),
                options,
                files,
                graph,
                params,
                manifests,
                script,
            },
            given,
        ))
    }

    /// Runs one plugin, pushing its findings; a failure that stops it is the `Err`.
    fn run_plugin(
        cx: &Context,
        anchor: FileId,
        spec: &PluginSpec,
        use_cache: bool,
        out: &mut Vec<Diagnostic>,
    ) -> Result<RunStats, Box<Diagnostic>> {
        let loc = entry_loc(cx, anchor, spec);
        let name = spec.name.as_str();
        let fail =
            |message: String, help: Option<String>| Box::new(failed(loc, name, message, help));
        let ix = cx.ix;

        let started = std::time::Instant::now();
        let (input, given) = prepare(cx, Some(anchor), spec).map_err(|e| fail(e, None))?;
        // The pin covers what the user wrote: the module, or the `.py` file.
        if let Some(expected) = &spec.sha256 {
            let pinned = match &input.script {
                Some(s) => s.source.as_bytes().to_vec(),
                None => std::fs::read(ix.root.join(&spec.path))
                    .map_err(|e| fail(format!("cannot read `{}`: {e}", spec.path), None))?,
            };
            let actual = sha256_hex(&pinned);
            if &actual != expected {
                return Err(fail(
                    format!(
                        "`{}` does not match its pinned sha256 and was not run",
                        spec.path
                    ),
                    Some(format!(
                        "expected {expected}\nactual   {actual}\nif you rebuilt or updated the plugin on purpose, set `sha256 = \"{actual}\"`"
                    )),
                ));
            }
        }
        let script_sha256 = input
            .script
            .as_ref()
            .map(|s| sha256_hex(s.source.as_bytes()));
        let input = serde_json::to_vec(&input)
            .map_err(|e| fail(format!("could not encode its input: {e}"), None))?;
        let prepare_ms = started.elapsed().as_millis();
        let path = if spec.is_script() {
            crate::plugin_runtime::for_plugin(&ix.root, spec.runtime.as_deref())
                .map_err(|e| fail(format!("cannot run `{}`: {e}", spec.path), None))?
        } else {
            ix.root.join(&spec.path)
        };
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => return Err(fail(format!("cannot read `{}`: {e}", path.display()), None)),
        };
        let policy = policy(spec, is_component(&bytes));
        let (fuel_limit, memory_limit, timeout_ms) =
            (policy.fuel, policy.memory_budget_bytes, policy.timeout_ms);
        let module_sha256 = sha256_hex(&bytes);
        let mut provenance = super::Provenance {
            path: spec.path.clone(),
            module_sha256,
            script_sha256,
            pinned: spec.sha256.is_some(),
            component: is_component(&bytes),
            fuel: fuel_limit,
            timeout_ms,
            memory_bytes: memory_limit,
            cached: false,
        };
        let key =
            use_cache.then(|| result_key(provenance.module_sha256.as_bytes(), &input, &policy));
        let cached = key.as_deref().and_then(results::get);
        let (ran, load_ms, elapsed_ms) = match cached.clone() {
            Some(ran) => (ran, 0, 0),
            None => {
                let started = std::time::Instant::now();
                let loaded = match load(path, bytes, policy) {
                    Ok(l) => l,
                    Err(e) => return Err(fail(format!("could not be loaded: {e}"), None)),
                };
                let load_ms = started.elapsed().as_millis();
                let report = match &loaded.guest {
                    Guest::Module(m) => loaded.sandbox.run(m, "_start", &input, ()),
                    Guest::Component(c) => loaded.sandbox.run_component(c, &input, ()),
                };
                let report = match report {
                    Ok(r) => r,
                    Err(e) => return Err(fail(format!("could not be started: {e}"), None)),
                };
                let stderr = stderr_tail(&report.stderr);
                match &report.outcome {
                    Outcome::Exited(0) => {}
                    Outcome::Exited(code) => {
                        return Err(fail(format!("exited with code {code}"), stderr));
                    }
                    Outcome::Violation(v) => {
                        let help = Some(match stderr {
                            Some(s) => format!("{}\n{s}", limit_help(v)),
                            None => limit_help(v),
                        });
                        return Err(fail(format!("stopped by the sandbox: {v}"), help));
                    }
                    Outcome::Trap(m) => {
                        let first = m.lines().next().unwrap_or("");
                        return Err(fail(format!("crashed: {first}"), stderr));
                    }
                }
                if report.stdout_truncated {
                    return Err(fail(
                        format!("printed more than {STDOUT_LIMIT} bytes of output"),
                        None,
                    ));
                }
                let stdout = String::from_utf8(report.stdout).map_err(|e| {
                    fail(
                        format!("printed output that is not rosfix plugin JSON: {e}"),
                        None,
                    )
                })?;
                let ran = Ran {
                    stdout,
                    fuel: report.fuel_consumed,
                    peak_memory: report.peak_budget_bytes,
                };
                (ran, load_ms, report.elapsed.as_millis())
            }
        };
        let started = std::time::Instant::now();
        let output: Output = match serde_json::from_str(&ran.stdout) {
            Ok(o) => o,
            Err(e) => {
                return Err(fail(
                    format!("printed output that is not rosfix plugin JSON: {e}"),
                    Some("see docs/PLUGINS.md for the output format".into()),
                ));
            }
        };

        let rules = match rule_meta(output.rules) {
            Ok(r) => r,
            Err(reason) => return Err(fail(format!("declared invalid rules: {reason}"), None)),
        };
        for line in output.log.iter().take(MAX_LOG_LINES) {
            let line: String = line.trim().chars().take(MAX_LOG_CHARS).collect();
            if !line.is_empty() {
                out.push(Diagnostic::new(
                    "W003",
                    loc,
                    format!("plugin `{name}`: {line}"),
                ));
            }
        }

        let total = output.findings.len();
        let mut rejected = 0;
        let mut first_reason = None;
        let mut reported = 0;
        for f in output.findings.into_iter().take(MAX_FINDINGS) {
            match finding(cx, &given, spec, &rules, f) {
                Ok(Some(d)) => {
                    reported += 1;
                    out.push(d);
                }
                Ok(None) => {} // turned off in rosfix.toml
                Err(reason) => {
                    rejected += 1;
                    first_reason.get_or_insert(reason);
                }
            }
        }
        if let Some(reason) = first_reason {
            out.push(*fail(
                format!("{rejected} finding(s) were invalid and dropped; the first: {reason}"),
                None,
            ));
        }
        if total > MAX_FINDINGS {
            out.push(*fail(
                format!("reported {total} findings; only the first {MAX_FINDINGS} are shown"),
                None,
            ));
        }
        let mut declared: Vec<DeclaredRule> = rules
            .into_iter()
            .map(|(id, m)| DeclaredRule {
                id,
                summary: m.summary,
                severity: m.severity,
                url: m.url,
            })
            .collect();
        declared.sort_by(|a, b| a.id.cmp(&b.id));
        let report_ms = started.elapsed().as_millis();
        // Only output that passed every check above is kept: a plugin that printed
        // invalid JSON runs again next time.
        if let (Some(key), None) = (&key, &cached) {
            results::put(key, &ran);
        }
        provenance.cached = cached.is_some();
        if let Ok(mut p) = super::provenances().lock() {
            p.insert((ix.root.clone(), spec.name.clone()), provenance);
        }
        Ok(RunStats {
            fuel_used: ran.fuel,
            fuel_limit,
            elapsed_ms,
            findings: reported,
            rules: declared,
            prepare_ms,
            load_ms,
            report_ms,
            input_bytes: input.len(),
            output_bytes: ran.stdout.len(),
            peak_memory: ran.peak_memory,
            memory_limit,
            timeout_ms,
            cached: cached.is_some(),
        })
    }

    /// What to change in rosfix.toml when a sandbox limit stopped a plugin.
    fn limit_help(v: &hostbound::Violation) -> String {
        use hostbound::Violation as V;
        match v {
            V::FuelExhausted { limit } => format!(
                "the plugin needs more computation than `fuel = {limit}` allows; if that is expected, set `fuel = {}` on its entry in rosfix.toml",
                limit.saturating_mul(4)
            ),
            V::Timeout { limit_ms } => format!(
                "the plugin ran longer than `timeout_ms = {limit_ms}`; if that is expected, set `timeout_ms = {}` on its entry (at most 600000)",
                (limit_ms.saturating_mul(4)).min(600_000)
            ),
            V::MemoryBudget { limit, .. } => format!(
                "the plugin needs more memory than `memory_mb = {}`; if that is expected, set `memory_mb = {}` on its entry (at most 4096)",
                limit / MIB,
                (limit / MIB).saturating_mul(2).min(4096)
            ),
            V::ImportDenied(_) => "plugins may only import WASI; build the plugin for wasm32-wasip1 (Rust) or as a WASI 0.2 command component".into(),
            _ => "see the limits table in docs/PLUGINS.md".into(),
        }
    }

    fn valid_rule_id(id: &str) -> Result<(), String> {
        let ok = !id.is_empty()
            && id.chars().count() <= MAX_RULE_CHARS
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
        if ok {
            Ok(())
        } else {
            Err(format!(
                "rule id `{}` must be 1-{MAX_RULE_CHARS} characters of A-Z, a-z, 0-9, `_`, `-`, `.`",
                id.chars().take(80).collect::<String>()
            ))
        }
    }

    fn parse_severity(s: &str) -> Result<Severity, String> {
        Severity::parse(s).ok_or_else(|| format!("severity `{s}` is not info, warning or error"))
    }

    /// Validates the rules a plugin declared. An empty list means "not declared".
    fn rule_meta(rules: Vec<RuleInfo>) -> Result<HashMap<String, RuleMeta>, String> {
        if rules.len() > MAX_RULES {
            return Err(format!("more than {MAX_RULES} rules"));
        }
        let mut out = HashMap::new();
        for r in rules {
            valid_rule_id(&r.id)?;
            let summary = r.summary.trim();
            if summary.is_empty() {
                return Err(format!("rule `{}` has an empty summary", r.id));
            }
            let severity = r.severity.as_deref().map(parse_severity).transpose()?;
            let url = match r.url.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(u) if u.starts_with("https://") || u.starts_with("http://") => {
                    Some(u.to_string())
                }
                Some(u) => return Err(format!("rule `{}`: url `{u}` is not http(s)", r.id)),
            };
            let meta = RuleMeta {
                summary: truncate(summary),
                severity,
                url,
            };
            if out.insert(r.id.clone(), meta).is_some() {
                return Err(format!("rule `{}` is declared twice", r.id));
            }
        }
        Ok(out)
    }

    /// The byte offset of a 1-based (line, column) in `file`, or why it is out of range.
    fn offset(
        cx: &Context,
        id: FileId,
        path: &str,
        line: usize,
        column: usize,
    ) -> Result<usize, String> {
        cx.ix
            .file(id)
            .offset_of(line, column)
            .ok_or_else(|| format!("`{path}` has no line {line}"))
    }

    /// The id of a file the plugin may point at.
    fn given_file(cx: &Context, given: &HashSet<FileId>, path: &str) -> Result<FileId, String> {
        cx.ix
            .sources
            .find_by_rel(path)
            .filter(|id| given.contains(id))
            .ok_or_else(|| format!("`{path}` is not one of the files it was given"))
    }

    /// A plugin's fix as text edits: every edit in a given file, none overlapping.
    fn fix(
        cx: &Context,
        given: &HashSet<FileId>,
        spec: &PluginSpec,
        f: FixIn,
    ) -> Result<Fix, String> {
        let description = f.description.trim();
        if description.is_empty() {
            return Err("a fix has an empty description".into());
        }
        if f.edits.is_empty() || f.edits.len() > MAX_EDITS {
            return Err(format!("a fix must have 1-{MAX_EDITS} edits"));
        }
        let mut edits = Vec::new();
        for e in f.edits {
            if e.text.len() > MAX_EDIT_TEXT {
                return Err(format!(
                    "a fix edit inserts more than {} KiB",
                    MAX_EDIT_TEXT / 1024
                ));
            }
            let id = given_file(cx, given, &e.path)?;
            let start = offset(cx, id, &e.path, e.line, e.column)?;
            let end = offset(cx, id, &e.path, e.end_line, e.end_column)?;
            if end < start {
                return Err(format!("a fix edit in `{}` ends before it starts", e.path));
            }
            edits.push(TextEdit {
                file: id,
                start,
                end,
                replacement: e.text,
            });
        }
        edits.sort_by_key(|e| (e.file, e.start, e.end));
        if edits
            .windows(2)
            .any(|w| w[0].file == w[1].file && w[1].start < w[0].end)
        {
            return Err("a fix has overlapping edits".into());
        }
        Ok(Fix {
            description: truncate(description),
            safety: if spec.allow_fixes {
                FixSafety::Safe
            } else {
                FixSafety::Suggestion
            },
            edits,
        })
    }

    /// Validates one plugin finding and turns it into a W001 diagnostic; `None` when the
    /// plugin's rule is turned off in rosfix.toml.
    fn finding(
        cx: &Context,
        given: &HashSet<FileId>,
        spec: &PluginSpec,
        rules: &HashMap<String, RuleMeta>,
        f: Finding,
    ) -> Result<Option<Diagnostic>, String> {
        let plugin = spec.name.as_str();
        valid_rule_id(&f.rule)?;
        let meta = rules.get(&f.rule);
        if !rules.is_empty() && meta.is_none() {
            return Err(format!(
                "rule `{}` is not one of the rules it declared",
                f.rule
            ));
        }
        let setting = spec
            .rule_settings
            .iter()
            .find(|(id, _)| *id == f.rule)
            .map(|(_, s)| *s);
        if setting == Some(RuleSetting::Off) {
            return Ok(None);
        }
        let message = f.message.trim();
        if message.is_empty() {
            return Err(format!("rule `{}` reported an empty message", f.rule));
        }
        let id = given_file(cx, given, &f.path)?;
        let file = cx.ix.file(id);
        let line = f.line.unwrap_or(1);
        let start = file
            .offset_of(line, f.column.unwrap_or(1))
            .ok_or_else(|| format!("`{}` has no line {line}", f.path))?;
        let end = file.offset_of(line, usize::MAX).unwrap_or(start);
        // rosfix.toml wins, then the finding, then the rule's declared default.
        let severity = match setting {
            Some(RuleSetting::On(s)) => Some(s),
            _ => match f.severity.as_deref() {
                Some(s) => Some(parse_severity(s)?),
                None => meta.and_then(|m| m.severity),
            },
        };
        if f.related.len() > MAX_RELATED {
            return Err(format!("more than {MAX_RELATED} related locations"));
        }
        let mut related = Vec::new();
        for r in &f.related {
            let rid = given_file(cx, given, &r.path)?;
            let line = r.line.unwrap_or(1);
            let rstart = offset(cx, rid, &r.path, line, r.column.unwrap_or(1))?;
            let rend = cx
                .ix
                .file(rid)
                .offset_of(line, usize::MAX)
                .unwrap_or(rstart);
            let rmsg = r.message.trim();
            if rmsg.is_empty() {
                return Err("a related location has an empty message".into());
            }
            related.push(Related {
                loc: Loc::new(rid, rstart, rend.max(rstart)),
                message: truncate(rmsg),
            });
        }
        let fix = f.fix.map(|fx| fix(cx, given, spec, fx)).transpose()?;
        let mut d = Diagnostic::new(
            "W001",
            Loc::new(id, start, end.max(start)),
            format!("{plugin}/{}: {}", f.rule, truncate(message)),
        );
        if let Some(s) = severity {
            d = d.severity(s);
        }
        if let Some(h) = f.help.as_deref().map(str::trim).filter(|h| !h.is_empty()) {
            d = d.help(truncate(h));
        }
        d.related = related;
        d.fix = fix;
        if let Some(m) = meta
            && let Some(url) = &m.url
        {
            d.references.push((m.summary.clone(), url.clone()));
        }
        Ok(Some(d))
    }

    fn truncate(s: &str) -> String {
        if s.chars().count() <= MAX_MESSAGE_CHARS {
            return s.to_string();
        }
        let mut t: String = s.chars().take(MAX_MESSAGE_CHARS).collect();
        t.push('…');
        t
    }

    /// The launch graph as plugins see it: a stable, documented subset of
    /// [`crate::resolve::Graph`] (docs/PLUGINS.md, "graph").
    mod graph {
        use crate::agents::Context;
        use crate::facts::{
            BuildType, DepKind, Durability, EndpointKind, LaunchNodeKind, ParamValue, QosSpec,
            Reliability,
        };
        use crate::resolve::{ImplStatus, NodeInstance, instance_endpoints};
        use crate::source::Loc;
        use serde::Serialize;
        use serde_json::Value;

        #[derive(Serialize)]
        pub(super) struct Graph {
            launch_files: Vec<LaunchFile>,
        }

        #[derive(Serialize)]
        struct LaunchFile {
            root: String,
            /// Some launch content could not be interpreted; the node list may be incomplete.
            partial: bool,
            nodes: Vec<Node>,
        }

        #[derive(Serialize)]
        struct At {
            path: String,
            line: usize,
            column: usize,
        }

        #[derive(Serialize)]
        struct Node {
            kind: &'static str,
            package: Option<String>,
            executable: Option<String>,
            name: Option<String>,
            namespace: String,
            fq_name: Option<String>,
            declared_at: At,
            implementation: &'static str,
            parameters: Vec<Param>,
            remaps: Vec<Remap>,
            endpoints: Vec<Endpoint>,
            /// False when some endpoints may be missing (unlinked source, unknown name).
            endpoints_complete: bool,
        }

        #[derive(Serialize)]
        struct Param {
            name: String,
            value: Value,
            raw: Option<String>,
            at: At,
        }

        #[derive(Serialize)]
        struct Remap {
            from: String,
            to: String,
        }

        #[derive(Serialize)]
        struct Endpoint {
            kind: &'static str,
            name: String,
            #[serde(rename = "type")]
            msg_type: Option<String>,
            qos: Qos,
            at: At,
        }

        #[derive(Serialize)]
        struct Qos {
            reliability: Option<&'static str>,
            durability: Option<&'static str>,
            depth: Option<u32>,
            keep_all: bool,
        }

        fn at(cx: &Context, loc: Loc) -> At {
            let f = cx.ix.file(loc.file);
            let (line, column) = f.line_col(loc.start);
            At {
                path: f.rel_path.clone(),
                line,
                column,
            }
        }

        fn value(v: &ParamValue) -> Value {
            v.to_json()
        }

        fn kind(k: &LaunchNodeKind) -> &'static str {
            match k {
                LaunchNodeKind::Node => "node",
                LaunchNodeKind::LifecycleNode => "lifecycle_node",
                LaunchNodeKind::Composable => "composable",
                LaunchNodeKind::Container => "container",
            }
        }

        fn endpoint_kind(k: EndpointKind) -> &'static str {
            match k {
                EndpointKind::Publisher => "publisher",
                EndpointKind::Subscription => "subscription",
                EndpointKind::ServiceServer => "service_server",
                EndpointKind::ServiceClient => "service_client",
                EndpointKind::ActionServer => "action_server",
                EndpointKind::ActionClient => "action_client",
            }
        }

        fn qos(q: &QosSpec) -> Qos {
            Qos {
                reliability: q.reliability.map(|r| match r {
                    Reliability::Reliable => "reliable",
                    Reliability::BestEffort => "best_effort",
                }),
                durability: q.durability.map(|d| match d {
                    Durability::Volatile => "volatile",
                    Durability::TransientLocal => "transient_local",
                }),
                depth: q.depth,
                keep_all: q.keep_all,
            }
        }

        fn node(cx: &Context, n: &NodeInstance) -> Node {
            let (endpoints, complete) = instance_endpoints(cx.ix, n);
            Node {
                kind: kind(&n.decl.kind),
                package: n.pkg.clone(),
                executable: n.exec.clone(),
                name: n.name.clone(),
                namespace: n.namespace.clone(),
                fq_name: n.fq_name.clone(),
                declared_at: at(cx, n.decl.loc),
                implementation: match n.impl_status {
                    ImplStatus::Resolved => "resolved",
                    ImplStatus::External => "external",
                    ImplStatus::Unresolved => "unresolved",
                },
                parameters: n
                    .params
                    .iter()
                    .map(|p| Param {
                        name: p.name.clone(),
                        value: p.value.as_ref().map_or(Value::Null, value),
                        raw: p.raw.clone(),
                        at: at(cx, p.value_loc),
                    })
                    .collect(),
                remaps: n
                    .remaps
                    .iter()
                    .map(|(from, to, _)| Remap {
                        from: from.clone(),
                        to: to.clone(),
                    })
                    .collect(),
                endpoints: endpoints
                    .iter()
                    .map(|e| Endpoint {
                        kind: endpoint_kind(e.kind),
                        name: e.name.clone(),
                        msg_type: e.msg_type.clone(),
                        qos: qos(&e.qos),
                        at: at(cx, e.loc),
                    })
                    .collect(),
                endpoints_complete: complete,
            }
        }

        impl Graph {
            /// Every file path the graph points at (launch files, node declarations,
            /// parameter values, endpoint sources).
            pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
                self.launch_files.iter().flat_map(|l| {
                    std::iter::once(l.root.as_str()).chain(l.nodes.iter().flat_map(|n| {
                        std::iter::once(n.declared_at.path.as_str())
                            .chain(n.parameters.iter().map(|p| p.at.path.as_str()))
                            .chain(n.endpoints.iter().map(|e| e.at.path.as_str()))
                    }))
                })
            }
        }

        /// A parameter file as plugins see it (`include = ["params"]`).
        #[derive(Serialize)]
        pub(super) struct ParamFile {
            path: String,
            sections: Vec<ParamSection>,
        }

        #[derive(Serialize)]
        struct ParamSection {
            /// The node key as written (`controller_server`, `/**`, `ns/node`).
            node: String,
            at: At,
            params: Vec<Param>,
        }

        impl ParamFile {
            pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
                std::iter::once(self.path.as_str()).chain(self.sections.iter().flat_map(|s| {
                    std::iter::once(s.at.path.as_str())
                        .chain(s.params.iter().map(|p| p.at.path.as_str()))
                }))
            }
        }

        /// A package manifest as plugins see it (`include = ["manifests"]`).
        #[derive(Serialize)]
        pub(super) struct Manifest {
            path: String,
            name: String,
            /// Workspace-relative package directory ("" for the root).
            dir: String,
            build_type: &'static str,
            depends: Vec<Dependency>,
        }

        #[derive(Serialize)]
        struct Dependency {
            name: String,
            kind: &'static str,
            at: At,
        }

        impl Manifest {
            pub(super) fn paths(&self) -> impl Iterator<Item = &str> {
                std::iter::once(self.path.as_str())
                    .chain(self.depends.iter().map(|d| d.at.path.as_str()))
            }
        }

        pub(super) fn params(cx: &Context) -> Vec<ParamFile> {
            cx.ix
                .param_files
                .iter()
                .filter(|(id, _)| !cx.ix.external_files.contains(id))
                .map(|(id, pf)| ParamFile {
                    path: cx.ix.file(*id).rel_path.clone(),
                    sections: pf
                        .sections
                        .iter()
                        .map(|s| ParamSection {
                            node: s.node_key.clone(),
                            at: at(cx, s.key_loc),
                            params: s
                                .params
                                .iter()
                                .map(|e| Param {
                                    name: e.name.clone(),
                                    value: value(&e.value),
                                    raw: e.raw.clone(),
                                    at: at(cx, e.value_loc),
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect()
        }

        pub(super) fn manifests(cx: &Context) -> Vec<Manifest> {
            cx.ix
                .packages
                .iter()
                .filter(|p| !cx.ix.external_files.contains(&p.manifest))
                .map(|p| Manifest {
                    path: cx.ix.file(p.manifest).rel_path.clone(),
                    name: p.name.clone(),
                    dir: p.dir.clone(),
                    build_type: match p.build_type {
                        BuildType::AmentCmake => "ament_cmake",
                        BuildType::AmentPython => "ament_python",
                        BuildType::Cmake => "cmake",
                        BuildType::Unknown => "unknown",
                    },
                    depends: p
                        .deps
                        .iter()
                        .map(|d| Dependency {
                            name: d.name.clone(),
                            kind: match d.kind {
                                DepKind::Depend => "depend",
                                DepKind::Build => "build",
                                DepKind::BuildExport => "build_export",
                                DepKind::Exec => "exec",
                                DepKind::Test => "test",
                                DepKind::BuildTool => "buildtool",
                            },
                            at: at(cx, d.loc),
                        })
                        .collect(),
                })
                .collect()
        }

        pub(super) fn build(cx: &Context) -> Graph {
            Graph {
                launch_files: cx
                    .graph
                    .roots
                    .iter()
                    .filter(|r| !cx.ix.external_files.contains(&r.root))
                    .map(|r| LaunchFile {
                        root: cx.ix.file(r.root).rel_path.clone(),
                        partial: r.partial,
                        nodes: r.nodes.iter().map(|n| node(cx, n)).collect(),
                    })
                    .collect(),
            }
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        crate::plugin_kit::sha256_hex(bytes)
    }

    /// The last few lines the plugin wrote to stderr, as help text.
    fn stderr_tail(stderr: &[u8]) -> Option<String> {
        let text = String::from_utf8_lossy(stderr);
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            return None;
        }
        let tail = &lines[lines.len().saturating_sub(5)..];
        Some(format!("plugin stderr:\n{}", truncate(&tail.join("\n"))))
    }
}
