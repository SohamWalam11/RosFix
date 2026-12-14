//! `rosfix mcp`: a Model Context Protocol server over stdio, so an AI assistant can query
//! the analysis (findings, rules, parameter provenance, launch graph, topics and nodes),
//! check a proposed edit before making it, and preview or apply the fixes rosfix has
//! verified.
//!
//! Messages are JSON-RPC 2.0, one per line (the MCP stdio transport). The server speaks both
//! protocol eras:
//! - 2024-11-05 to 2025-11-25: the client opens with `initialize`;
//! - 2026-07-28: no handshake; every request carries its protocol version and client
//!   capabilities in `_meta`, and `server/discover` describes the server.
//!
//! The era is read from each request (a request with a version in `_meta` is modern), so the
//! server keeps no state between messages.
//!
//! Writing to the workspace is off unless the server was started with `--allow-write`, or
//! the user confirms the fixes through the client (2026-07-28 form elicitation: the client
//! asks the user and sends the answer back). Either way only verified fixes are written:
//! the same re-analysis `rosfix fix` does. Nothing here uses the network.

use crate::config::Config;
use crate::engine::{self, Analysis, Options};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// Protocol versions without the `initialize` handshake, newest first.
const MODERN: &[&str] = &["2026-07-28"];
/// Protocol versions negotiated with `initialize`, newest first.
const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CAPS: &str = "io.modelcontextprotocol/clientCapabilities";
const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";

const INVALID_PARAMS: i64 = -32602;
const METHOD_NOT_FOUND: i64 = -32601;
const UNSUPPORTED_VERSION: i64 = -32022;
/// Resource not found before 2026-07-28 (since then: invalid params).
const LEGACY_NOT_FOUND: i64 = -32002;

/// How long a client may cache the tool list, the resource list and the documentation: they
/// change only with the server's flags or version.
const TTL_MS: u64 = 3_600_000;

/// The key of the one input request `fix_apply` makes.
const CONFIRM: &str = "confirm_fixes";

const INSTRUCTIONS: &str = "rosfix finds ROS 2 misconfigurations that fail silently. Call `check` on a workspace first. `explain_finding` gives a finding with its rule and verified fix; `why` shows where a parameter's value comes from; `topic` and `node` show the launch graph around a name. Before editing launch, parameter or package files yourself, pass the edit to `verify_edit`: it reports the findings the edit fixes and introduces, without writing. `fix_preview` shows rosfix's own verified fixes.";

/// Resolves a tool's `path` argument (None: the server's workspace) to what an analysis
/// needs. The command line owns configuration loading, so it supplies this.
pub type Prepare<'a> = dyn Fn(Option<&str>) -> Result<(PathBuf, Config, Options), String> + 'a;

pub struct Server<'a> {
    prepare: &'a Prepare<'a>,
    allow_write: bool,
    /// What the last analysis leaves for the next one on the same workspace.
    reuse: std::sync::Mutex<Option<Reuse>>,
}

/// The parse cache and snapshot of the last analysis. A call on the same workspace with
/// the same configuration parses again only the files whose content changed and runs
/// again only the agents that read them. Content hashes decide what changed, so edits
/// made between calls (by the user, the assistant or `fix_apply`) are always seen.
struct Reuse {
    key: u64,
    cache: std::sync::Arc<crate::workspace::ExtractCache>,
    previous: std::sync::Arc<crate::engine::Snapshot>,
}

/// What an analysis depends on besides file contents: the workspace, the configuration
/// file's text and the options that select distribution, prefixes and agents.
fn reuse_key(root: &std::path::Path, config: &Config, opts: &Options) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    root.hash(&mut h);
    config.source.hash(&mut h);
    config
        .source
        .as_ref()
        .and_then(|s| std::fs::read(s).ok())
        .hash(&mut h);
    opts.distro.hash(&mut h);
    opts.prefixes.hash(&mut h);
    opts.agents.hash(&mut h);
    h.finish()
}

/// A JSON-RPC error: code, message and optional data.
type RpcError = (i64, String, Option<Value>);

/// What one request says about its client.
struct Ctx<'v> {
    /// The request carries a 2026-07-28 version in `_meta`.
    modern: bool,
    /// The client can show the user a form (2026-07-28 elicitation, form mode).
    can_ask: bool,
    /// `inputResponses` of a retried request.
    responses: &'v Value,
    /// `requestState` of a retried request, as the server sent it.
    state: Option<&'v str>,
}

/// The outcome of a tool call.
enum Reply {
    /// Text for the model and the same data as structured content.
    Done { text: String, data: Value },
    /// The user must answer first (2026-07-28 multi round-trip): the client shows
    /// `requests`, then retries the call with the answers and `state`.
    Ask { requests: Value, state: String },
}

fn done(text: impl Into<String>, data: Value) -> Result<Reply, String> {
    Ok(Reply::Done {
        text: text.into(),
        data,
    })
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

fn to_value<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

/// An object schema with the given properties, of which `required` must be present.
fn object(props: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": props, "required": required})
}

fn array_of(items: Value) -> Value {
    json!({"type": "array", "items": items})
}

fn any_array() -> Value {
    json!({"type": "array"})
}

fn tool(name: &str, title: &str, description: &str, input: Value, output: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "outputSchema": output,
        "annotations": {"readOnlyHint": true, "openWorldHint": false}
    })
}

/// The tools this server offers. `fix_apply` needs `--allow-write`, or a client that can ask
/// the user to confirm.
fn tools(allow_write: bool, can_ask: bool) -> Value {
    let path = json!({"type": "string", "description": "Workspace or package directory; default: the server's workspace"});
    let s = json!({"type": "string"});
    let finding = object(
        json!({"rule": s, "severity": s, "message": s, "location": {"type": "object"}}),
        &["rule", "severity", "message"],
    );
    let fix_item = object(
        json!({"rule": s, "message": s, "description": s, "files": array_of(s.clone())}),
        &["rule", "description"],
    );
    let mut t = vec![
        tool(
            "check",
            "Check workspace",
            "Analyse a ROS 2 workspace and return every finding as JSON: rule, severity, message, file and line, help, and a fix when rosfix has one.",
            json!({"type": "object", "properties": {
                "path": path,
                "rule": {"type": "string", "description": "Only findings of this rule, for example P003"}
            }}),
            object(
                json!({"diagnostics": array_of(finding.clone())}),
                &["diagnostics"],
            ),
        ),
        tool(
            "explain",
            "Explain rule",
            "Explain one rosfix rule: what it detects, why ROS 2 fails silently, and how to fix it.",
            object(
                json!({"rule": {"type": "string", "description": "Rule ID, for example P003"}}),
                &["rule"],
            ),
            object(
                json!({"rule": s, "name": s, "severity": s, "agent": s, "summary": s, "explanation": s}),
                &[
                    "rule",
                    "name",
                    "severity",
                    "agent",
                    "summary",
                    "explanation",
                ],
            ),
        ),
        tool(
            "explain_finding",
            "Explain finding",
            "The findings of one rule (optionally in one file or on one line), with the rule's explanation and the verified fix for them as a unified diff, if rosfix has one.",
            object(
                json!({
                    "rule": {"type": "string", "description": "Rule ID, for example P003"},
                    "file": {"type": "string", "description": "Only findings in a file whose workspace-relative path contains this"},
                    "line": {"type": "integer", "description": "Only findings starting on this line"},
                    "path": path
                }),
                &["rule"],
            ),
            object(
                json!({"findings": array_of(finding.clone()), "rule": {"type": "object"}, "fix": {"type": ["string", "null"]}}),
                &["findings", "rule", "fix"],
            ),
        ),
        tool(
            "why",
            "Parameter provenance",
            "Where a node's parameters come from: the declaration, every file or launch value that sets them, and which value wins.",
            object(
                json!({
                    "node": {"type": "string", "description": "Fully qualified node name (/ns/name) or its name"},
                    "param": {"type": "string", "description": "Only this parameter"},
                    "path": path
                }),
                &["node"],
            ),
            object(json!({"nodes": any_array()}), &["nodes"]),
        ),
        tool(
            "graph",
            "Launch graph",
            "The resolved launch graph: launched nodes with their names, namespaces and remappings, and the topics that connect them. The structured result is always the JSON form.",
            json!({"type": "object", "properties": {
                "path": path,
                "format": {"type": "string", "enum": ["text", "json", "mermaid"], "description": "Text form. Default: json"}
            }}),
            object(json!({"graphs": any_array()}), &["graphs"]),
        ),
        tool(
            "topic",
            "Topic",
            "One topic of the launch graph, by its resolved name (after namespaces and remaps) or its last segment: its message type, publishers and subscribers in each launch graph, and the findings that name it.",
            object(
                json!({"name": {"type": "string", "description": "Topic name, for example /cmd_vel or cmd_vel"}, "path": path}),
                &["name"],
            ),
            object(
                json!({"topics": any_array(), "findings": array_of(finding.clone())}),
                &["topics", "findings"],
            ),
        ),
        tool(
            "node",
            "Node",
            "One launched node, by its fully qualified name or its name: its executable, the topics it publishes and subscribes, where each parameter comes from, and the findings that name it.",
            object(
                json!({"name": {"type": "string", "description": "Node name, for example /robot/controller or controller"}, "path": path}),
                &["name"],
            ),
            object(
                json!({"nodes": any_array(), "parameters": any_array(), "findings": array_of(finding.clone())}),
                &["nodes", "parameters", "findings"],
            ),
        ),
        tool(
            "verify_edit",
            "Verify an edit",
            "Re-analyse the workspace with proposed edits applied in memory and report the findings they fix and the findings they introduce. Writes nothing. Each edit replaces text that occurs exactly once in an existing workspace file.",
            object(
                json!({
                    "edits": array_of(object(json!({
                        "file": {"type": "string", "description": "Workspace-relative path"},
                        "old_text": {"type": "string", "description": "Text to replace; must occur exactly once"},
                        "new_text": {"type": "string"}
                    }), &["file", "old_text", "new_text"])),
                    "path": path
                }),
                &["edits"],
            ),
            object(
                json!({"fixed": array_of(finding.clone()), "introduced": array_of(finding.clone()), "remaining": {"type": "integer"}}),
                &["fixed", "introduced", "remaining"],
            ),
        ),
        tool(
            "diff",
            "Compare launch files",
            "Compare the nodes two launch files start: nodes only one starts, and parameters, remaps and executables that differ.",
            object(
                json!({
                    "a": {"type": "string", "description": "First launch file (path or a unique part of it)"},
                    "b": {"type": "string", "description": "Second launch file"},
                    "path": path
                }),
                &["a", "b"],
            ),
            object(json!({"a": s, "b": s}), &["a", "b"]),
        ),
        tool(
            "drift",
            "Compare with a running system",
            "Compare the parameters the files give each node with a parameter dump of the running system (`ros2 param dump`): values that differ, values not applied, and running nodes no launch file starts.",
            json!({"type": "object", "properties": {
                "dump": {"type": "string", "description": "The dump's YAML text"},
                "dump_file": {"type": "string", "description": "Path of a dump file (relative to the workspace)"},
                "path": path
            }}),
            object(
                json!({"items": any_array(), "nodes": {"type": "integer"}}),
                &["items", "nodes"],
            ),
        ),
        tool(
            "check_bag",
            "Compare with a recording",
            "Compare a rosbag's metadata.yaml (or `ros2 topic list -t` output) with the launch graph: type mismatches, QoS differences, recorded topics nobody publishes.",
            object(
                json!({
                    "bag": {"type": "string", "description": "Bag directory or metadata file (relative to the workspace)"},
                    "launch": {"type": "string", "description": "Also report topics this launch file publishes that the recording lacks"},
                    "path": path
                }),
                &["bag"],
            ),
            object(
                json!({"recorded": any_array(), "items": any_array()}),
                &["recorded", "items"],
            ),
        ),
        tool(
            "triage_log",
            "Explain a runtime log",
            "Explain the errors of a ROS 2 log (launch output, a crash) with the static findings that cause them.",
            json!({"type": "object", "properties": {
                "log": {"type": "string", "description": "The log text"},
                "log_file": {"type": "string", "description": "Path of a log file (relative to the workspace)"},
                "path": path
            }}),
            object(json!({"items": any_array()}), &["items"]),
        ),
        tool(
            "schema",
            "Parameter schema",
            "The JSON Schema of each launched node's parameters (names, types, defaults, constraints), to write valid parameter files.",
            json!({"type": "object", "properties": {
                "node": {"type": "string", "description": "Only this node (fully qualified or its name)"},
                "path": path
            }}),
            object(json!({"schemas": any_array()}), &["schemas"]),
        ),
        tool(
            "migrate",
            "Distribution migration",
            "The findings a move to another ROS distribution would add (for example humble to jazzy), from its knowledge pack.",
            object(
                json!({
                    "to": {"type": "string", "description": "Target distribution"},
                    "from": {"type": "string", "description": "Current distribution; default: rosfix.toml or ROS_DISTRO"},
                    "path": path
                }),
                &["to"],
            ),
            object(
                json!({"from": s, "to": s, "resolved": {"type": "integer"}, "unchanged": {"type": "integer"}, "diagnostics": array_of(finding.clone())}),
                &["from", "to", "diagnostics"],
            ),
        ),
        tool(
            "doctor",
            "Environment check",
            "Check the environment the server runs in: ROS distribution, sourced prefixes, knowledge pack. Explains findings that depend on installed packages.",
            json!({"type": "object", "properties": {}}),
            object(json!({"checks": any_array()}), &["checks"]),
        ),
        tool(
            "fix_preview",
            "Preview fixes",
            "The fixes rosfix has verified (each re-analysed: it removes its finding and adds none), as a unified diff. Writes nothing.",
            json!({"type": "object", "properties": {"path": path}}),
            object(
                json!({"fixes": array_of(fix_item.clone()), "rejected": any_array(), "diff": s}),
                &["fixes", "rejected", "diff"],
            ),
        ),
    ];
    if allow_write || can_ask {
        let how = if allow_write {
            "Write the verified fixes that fix_preview shows to the workspace."
        } else {
            "Write verified fixes to the workspace. The user is asked which ones first."
        };
        t.push(json!({
            "name": "fix_apply",
            "title": "Apply fixes",
            "description": format!("{how} Returns the files changed."),
            "inputSchema": {"type": "object", "properties": {"path": path}},
            "outputSchema": object(json!({"written": array_of(s.clone()), "diff": s}), &["written", "diff"]),
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false}
        }));
    }
    Value::Array(t)
}

/// `file:line` of a location.
fn at(a: &Analysis, loc: crate::source::Loc) -> String {
    let f = a.index.file(loc.file);
    format!("{}:{}", f.rel_path, f.line_col(loc.start).0)
}

/// The findings of `report::json` as values.
fn findings(a: &Analysis) -> Value {
    serde_json::from_str::<Value>(&crate::report::json(a))
        .map(|v| v["diagnostics"].clone())
        .unwrap_or_else(|_| json!([]))
}

/// The findings whose message names `name` in backquotes, as `report::json` gives them.
fn naming(a: &Analysis, names: &[String]) -> Value {
    let quoted: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
    let all = findings(a);
    let keep: Vec<Value> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| {
            let m = d["message"].as_str().unwrap_or_default();
            quoted.iter().any(|q| m.contains(q.as_str()))
        })
        .cloned()
        .collect();
    Value::Array(keep)
}

/// Matches a resolved name by itself or by its last segment.
fn name_matches(full: &str, query: &str) -> bool {
    let q = query.trim_end_matches('/');
    full == q
        || (!q.starts_with('/') && full.rsplit('/').next() == Some(q))
        || full.trim_start_matches('/') == q.trim_start_matches('/')
}

/// The workspace file a tool argument names (relative to `root` unless absolute).
fn read_arg_file(root: &Path, rel: &str) -> Result<String, String> {
    let p = Path::new(rel);
    let p = if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    };
    let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// A finding's identity across two analyses of the same workspace.
type Key = (String, &'static str, String);

fn keys(a: &Analysis) -> BTreeMap<Key, String> {
    a.diagnostics
        .iter()
        .map(|d| {
            (
                (
                    a.index.file(d.loc.file).rel_path.clone(),
                    d.rule,
                    d.message.clone(),
                ),
                at(a, d.loc),
            )
        })
        .collect()
}

fn key_value(k: &Key, loc: &str) -> Value {
    json!({
        "rule": k.1,
        "severity": crate::rules::find(k.1).map(|r| r.severity.as_str()).unwrap_or("warning"),
        "message": k.2,
        "location": {"file": k.0, "at": loc},
    })
}

/// A fix as data: rule, finding, description and the files it edits.
fn fix_value(a: &Analysis, f: &crate::fix::PlannedFix) -> Value {
    let mut files: Vec<String> = f
        .edits
        .iter()
        .map(|e| a.index.file(e.file).rel_path.clone())
        .collect();
    files.dedup();
    json!({"rule": f.rule, "message": f.message, "description": f.description, "files": files})
}

/// A short fingerprint of the fixes a confirmation was asked for, so an answer is applied
/// only to the same fixes (the workspace may have changed between the two requests).
fn fingerprint(labels: &[String], diff: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    labels.hash(&mut h);
    diff.hash(&mut h);
    format!("rosfix-fixes-{:016x}", h.finish())
}

impl<'a> Server<'a> {
    /// `prepare` resolves a tool's `path` argument; `allow_write` lets `fix_apply` write
    /// without asking the user.
    pub fn new(prepare: &'a Prepare<'a>, allow_write: bool) -> Self {
        Server {
            prepare,
            allow_write,
            reuse: Default::default(),
        }
    }

    fn analyze(&self, args: &Value) -> Result<(PathBuf, Config, Options, Analysis), String> {
        let (root, config, mut opts) = (self.prepare)(args["path"].as_str())?;
        let key = reuse_key(&root, &config, &opts);
        let mut reuse = self.reuse.lock().unwrap_or_else(|e| e.into_inner());
        match reuse.as_ref().filter(|r| r.key == key) {
            Some(r) => {
                opts.cache = Some(r.cache.clone());
                opts.previous = Some(r.previous.clone());
            }
            // Fix verification re-analyses; keep parsed facts so only patched files are parsed.
            None => opts.cache = Some(Default::default()),
        }
        let a = engine::analyze(&root, &config, &opts);
        *reuse = Some(Reuse {
            key,
            cache: opts.cache.clone().unwrap_or_default(),
            previous: std::sync::Arc::new(a.snapshot()),
        });
        // Later analyses of this call (fix verification) compare against this one.
        opts.previous = reuse.as_ref().map(|r| r.previous.clone());
        Ok((root, config, opts, a))
    }

    fn call(&self, name: &str, args: &Value, ctx: &Ctx) -> Result<Reply, String> {
        match name {
            "check" => {
                let (_, _, _, mut a) = self.analyze(args)?;
                if let Some(r) = args["rule"].as_str() {
                    a.diagnostics.retain(|d| d.rule.eq_ignore_ascii_case(r));
                }
                let text = crate::report::json(&a);
                let data = serde_json::from_str(&text).unwrap_or(Value::Null);
                done(text, data)
            }
            "explain" => {
                let id = args["rule"].as_str().ok_or("`rule` is required")?;
                let r = crate::rules::find(&id.to_ascii_uppercase()).ok_or_else(|| {
                    format!("no rule `{id}`; the check tool's findings name them")
                })?;
                done(
                    format!(
                        "{} {} ({}, agent {})\n\n{}\n\n{}",
                        r.id,
                        r.name,
                        r.severity.as_str(),
                        r.agent,
                        r.summary,
                        r.explanation
                    ),
                    json!({"rule": r.id, "name": r.name, "severity": r.severity.as_str(), "agent": r.agent, "summary": r.summary, "explanation": r.explanation}),
                )
            }
            "explain_finding" => {
                let id = args["rule"].as_str().ok_or("`rule` is required")?;
                let r = crate::rules::find(&id.to_ascii_uppercase())
                    .ok_or_else(|| format!("no rule `{id}`"))?;
                let (root, config, opts, mut a) = self.analyze(args)?;
                let file = args["file"].as_str();
                let line = args["line"].as_u64().map(|l| l as usize);
                let index = &a.index;
                let matches = |d: &crate::diag::Diagnostic| {
                    let f = index.file(d.loc.file);
                    d.rule == r.id
                        && file.is_none_or(|q| f.rel_path.contains(q))
                        && line.is_none_or(|l| f.line_col(d.loc.start).0 == l)
                };
                let keep: Vec<bool> = a.diagnostics.iter().map(matches).collect();
                let mut it = keep.iter();
                a.diagnostics.retain(|_| *it.next().unwrap_or(&false));
                if a.diagnostics.is_empty() {
                    return Err(format!(
                        "no {} finding matches; `check` with rule {} lists them",
                        r.id, r.id
                    ));
                }
                let fixes = crate::fix::run(&root, &config, &opts, &a, false);
                let diff = crate::fix::unified_diff(&fixes);
                let found = findings(&a);
                let text = format!(
                    "{} {} ({})\n\n{}\n\n{}\n\nFindings:\n{}\n\nVerified fix:\n{}",
                    r.id,
                    r.name,
                    r.severity.as_str(),
                    r.summary,
                    r.explanation,
                    pretty(&found),
                    if diff.is_empty() {
                        "none"
                    } else {
                        diff.as_str()
                    }
                );
                done(
                    text,
                    json!({
                        "findings": found,
                        "rule": {"rule": r.id, "name": r.name, "severity": r.severity.as_str(), "summary": r.summary, "explanation": r.explanation},
                        "fix": if diff.is_empty() { Value::Null } else { Value::String(diff) },
                    }),
                )
            }
            "why" => {
                let node = args["node"].as_str().ok_or("`node` is required")?;
                let (_, _, _, a) = self.analyze(args)?;
                let reports = crate::why::why(&a, node, args["param"].as_str());
                if reports.is_empty() {
                    return Err(format!("no launched node matches `{node}`"));
                }
                let v = to_value(&reports);
                done(pretty(&v), json!({"nodes": v}))
            }
            "graph" => {
                let (_, _, _, a) = self.analyze(args)?;
                let js = crate::report::graph_json(&a);
                let data = serde_json::from_str(&js).unwrap_or(Value::Null);
                let text = match args["format"].as_str().unwrap_or("json") {
                    "text" => crate::report::graph(&a),
                    "mermaid" => crate::report::graph_mermaid(&a),
                    _ => js,
                };
                done(text, data)
            }
            "topic" => {
                let q = args["name"].as_str().ok_or("`name` is required")?;
                let (_, _, _, a) = self.analyze(args)?;
                let g: Value =
                    serde_json::from_str(&crate::report::graph_json(&a)).unwrap_or(Value::Null);
                let mut topics = Vec::new();
                let mut names = Vec::new();
                for root in g["graphs"].as_array().into_iter().flatten() {
                    let node_name = |id: &Value| -> Value {
                        root["nodes"]
                            .as_array()
                            .and_then(|ns| ns.iter().find(|n| n["id"] == *id))
                            .map(|n| n["name"].clone())
                            .unwrap_or(Value::Null)
                    };
                    for t in root["topics"].as_array().into_iter().flatten() {
                        let tn = t["name"].as_str().unwrap_or_default();
                        if !name_matches(tn, q) {
                            continue;
                        }
                        names.push(tn.to_string());
                        let side = |k: &str| -> Vec<Value> {
                            t[k].as_array()
                                .into_iter()
                                .flatten()
                                .map(node_name)
                                .collect()
                        };
                        topics.push(json!({
                            "launch_file": root["file"], "name": tn, "type": t["type"],
                            "publishers": side("publishers"), "subscribers": side("subscribers"),
                        }));
                    }
                }
                if topics.is_empty() {
                    return Err(format!(
                        "no topic of the launch graph matches `{q}`; `graph` lists them"
                    ));
                }
                names.sort();
                names.dedup();
                let data = json!({"topics": topics, "findings": naming(&a, &names)});
                done(pretty(&data), data)
            }
            "node" => {
                let q = args["name"].as_str().ok_or("`name` is required")?;
                let (_, _, _, a) = self.analyze(args)?;
                let g: Value =
                    serde_json::from_str(&crate::report::graph_json(&a)).unwrap_or(Value::Null);
                let mut nodes = Vec::new();
                let mut names = Vec::new();
                for root in g["graphs"].as_array().into_iter().flatten() {
                    for n in root["nodes"].as_array().into_iter().flatten() {
                        let nn = n["name"].as_str().unwrap_or_default();
                        if !name_matches(nn, q) {
                            continue;
                        }
                        names.push(nn.to_string());
                        let on = |k: &str| -> Vec<Value> {
                            root["topics"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter(|t| {
                                    t[k].as_array().is_some_and(|ids| ids.contains(&n["id"]))
                                })
                                .map(|t| t["name"].clone())
                                .collect()
                        };
                        nodes.push(json!({
                            "launch_file": root["file"], "name": nn, "executable": n["executable"],
                            "source": n["source"], "conditional": n["conditional"],
                            "publishes": on("publishers"), "subscribes": on("subscribers"),
                        }));
                    }
                }
                if nodes.is_empty() {
                    return Err(format!(
                        "no launched node matches `{q}`; `graph` lists them"
                    ));
                }
                names.sort();
                names.dedup();
                let data = json!({
                    "nodes": nodes,
                    "parameters": to_value(&crate::why::why(&a, q, None)),
                    "findings": naming(&a, &names),
                });
                done(pretty(&data), data)
            }
            "verify_edit" => {
                let edits = args["edits"].as_array().ok_or("`edits` is required")?;
                if edits.is_empty() {
                    return Err("`edits` is empty".into());
                }
                let (root, config, opts, a) = self.analyze(args)?;
                let mut texts: BTreeMap<PathBuf, String> = BTreeMap::new();
                for (i, e) in edits.iter().enumerate() {
                    let file = e["file"]
                        .as_str()
                        .ok_or(format!("edit {}: `file` is required", i + 1))?;
                    let old = e["old_text"]
                        .as_str()
                        .ok_or(format!("edit {}: `old_text` is required", i + 1))?;
                    let new = e["new_text"]
                        .as_str()
                        .ok_or(format!("edit {}: `new_text` is required", i + 1))?;
                    let rel = file.replace('\\', "/");
                    let rel = rel.trim_start_matches("./");
                    let f = (0..a.index.sources.files.len())
                        .map(|id| a.index.file(id))
                        .find(|f| f.rel_path == rel || f.abs_path == Path::new(file))
                        .ok_or(format!(
                            "edit {}: `{file}` is not a file rosfix reads in this workspace",
                            i + 1
                        ))?;
                    let cur = texts
                        .get(&f.abs_path)
                        .cloned()
                        .unwrap_or_else(|| f.text.clone());
                    match cur.matches(old).count() {
                        1 => {}
                        0 => {
                            return Err(format!(
                                "edit {}: `old_text` does not occur in {rel}",
                                i + 1
                            ));
                        }
                        n => {
                            return Err(format!(
                                "edit {}: `old_text` occurs {n} times in {rel}; include more context",
                                i + 1
                            ));
                        }
                    }
                    texts.insert(f.abs_path.clone(), cur.replacen(old, new, 1));
                }
                let mut o = opts.clone();
                o.overrides.extend(texts);
                let after = engine::analyze(&root, &config, &o);
                let (before_k, after_k) = (keys(&a), keys(&after));
                let fixed: Vec<Value> = before_k
                    .iter()
                    .filter(|(k, _)| !after_k.contains_key(*k))
                    .map(|(k, l)| key_value(k, l))
                    .collect();
                let introduced: Vec<Value> = after_k
                    .iter()
                    .filter(|(k, _)| !before_k.contains_key(*k))
                    .map(|(k, l)| key_value(k, l))
                    .collect();
                let data = json!({"fixed": fixed, "introduced": introduced, "remaining": after.diagnostics.len()});
                let text = format!(
                    "The edit fixes {} finding(s) and introduces {}; {} remain. Nothing was written.\n\n{}",
                    fixed.len(),
                    introduced.len(),
                    after.diagnostics.len(),
                    pretty(&data)
                );
                done(text, data)
            }
            "diff" => {
                let qa = args["a"].as_str().ok_or("`a` is required")?;
                let qb = args["b"].as_str().ok_or("`b` is required")?;
                let (_, _, _, a) = self.analyze(args)?;
                let d = crate::diff::diff(&a, qa, qb)?;
                done(crate::diff::text(&d), to_value(&d))
            }
            "drift" => {
                let (root, _, _, a) = self.analyze(args)?;
                let text = match (args["dump"].as_str(), args["dump_file"].as_str()) {
                    (Some(t), _) => t.to_string(),
                    (None, Some(f)) => read_arg_file(&root, f)?,
                    (None, None) => {
                        return Err("give the dump as `dump` (text) or `dump_file` (path)".into());
                    }
                };
                let dump = crate::drift::read_dump(&text)?;
                let items = crate::drift::compare(&a, &dump);
                done(
                    crate::drift::text(&items, dump.len()),
                    json!({"items": to_value(&items), "nodes": dump.len()}),
                )
            }
            "check_bag" => {
                let bag = args["bag"].as_str().ok_or("`bag` is required")?;
                let (root, _, _, a) = self.analyze(args)?;
                let p = root.join(bag);
                let file = if p.is_dir() {
                    p.join("metadata.yaml")
                } else {
                    p
                };
                let text = read_arg_file(&root, &file.to_string_lossy())?;
                let observed = crate::live::read_observed(&text)?;
                let items = crate::live::compare(&a, &observed, args["launch"].as_str())?;
                done(
                    crate::live::text(&items, observed.len()),
                    json!({"recorded": to_value(&observed), "items": to_value(&items)}),
                )
            }
            "triage_log" => {
                let (root, _, _, a) = self.analyze(args)?;
                let log = match (args["log"].as_str(), args["log_file"].as_str()) {
                    (Some(t), _) => t.to_string(),
                    (None, Some(f)) => read_arg_file(&root, f)?,
                    (None, None) => {
                        return Err("give the log as `log` (text) or `log_file` (path)".into());
                    }
                };
                let items = crate::triage::run(&log, &a);
                done(
                    crate::triage::render(&items),
                    json!({"items": to_value(&items)}),
                )
            }
            "schema" => {
                let (_, _, _, a) = self.analyze(args)?;
                let mut all = crate::schema::schemas(&a);
                if let Some(n) = args["node"].as_str() {
                    all.retain(|s| name_matches(&s.node, n));
                }
                if all.is_empty() {
                    return Err("no launched node with a resolved implementation matches".into());
                }
                let v: Vec<Value> = all
                    .iter()
                    .map(|s| json!({"node": s.node, "param_files": s.param_files, "closed": s.closed, "schema": s.schema}))
                    .collect();
                let data = json!({"schemas": v});
                done(pretty(&data), data)
            }
            "migrate" => {
                let to = args["to"].as_str().ok_or("`to` is required")?;
                let (root, config, opts, _) = self.analyze(args)?;
                let from = args["from"]
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| config.distro.clone())
                    .or_else(|| std::env::var("ROS_DISTRO").ok().filter(|d| !d.is_empty()))
                    .ok_or("the current distribution is unknown: pass `from`, or set `distro` in rosfix.toml")?;
                let m = crate::migrate::run(&root, &config, &opts, &from, to)?;
                let data = json!({
                    "from": m.from, "to": m.to, "resolved": m.resolved, "unchanged": m.unchanged,
                    "diagnostics": findings(&m.after),
                });
                let text = format!(
                    "{} -> {}: {} new finding(s); {} reported on both; {} no longer reported.\n\n{}",
                    m.from,
                    m.to,
                    m.after.diagnostics.len(),
                    m.unchanged,
                    m.resolved,
                    pretty(&data["diagnostics"])
                );
                done(text, data)
            }
            "doctor" => {
                let env: BTreeMap<String, String> = std::env::vars().collect();
                let checks = crate::doctor::run(&env);
                done(
                    crate::doctor::text(&checks),
                    json!({"checks": to_value(&checks)}),
                )
            }
            "fix_preview" => {
                let (root, config, opts, a) = self.analyze(args)?;
                let r = crate::fix::run(&root, &config, &opts, &a, false);
                let diff = crate::fix::unified_diff(&r);
                let data = json!({
                    "fixes": r.applied.iter().map(|f| fix_value(&a, f)).collect::<Vec<_>>(),
                    "rejected": r.rejected.iter().map(|(f, why)| json!({"rule": f.rule, "message": f.message, "reason": why})).collect::<Vec<_>>(),
                    "diff": diff,
                });
                done(
                    if diff.is_empty() {
                        "No verified fixes.".to_string()
                    } else {
                        diff
                    },
                    data,
                )
            }
            "fix_apply" => self.fix_apply(args, ctx),
            _ => Err(format!("unknown tool `{name}`")),
        }
    }

    /// Writes verified fixes: all of them with `--allow-write`; otherwise the ones the user
    /// picks in a form the client shows (2026-07-28 multi round-trip).
    fn fix_apply(&self, args: &Value, ctx: &Ctx) -> Result<Reply, String> {
        if !self.allow_write && !ctx.can_ask {
            return Err("writing is off; start the server with `rosfix mcp --allow-write`, or use a client that can ask you to confirm fixes (MCP 2026-07-28 form elicitation)".into());
        }
        let (root, config, opts, mut a) = self.analyze(args)?;
        let r = crate::fix::run(&root, &config, &opts, &a, false);
        if r.applied.is_empty() {
            return done("No verified fixes.", json!({"written": [], "diff": ""}));
        }
        let r = if self.allow_write {
            r
        } else {
            let labels: Vec<String> = r
                .applied
                .iter()
                .map(|f| {
                    let v = fix_value(&a, f);
                    let files: Vec<&str> = v["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_str())
                        .collect();
                    format!("{}: {} ({})", f.rule, f.description, files.join(", "))
                })
                .collect();
            let state = fingerprint(&labels, &crate::fix::unified_diff(&r));
            let answer = ctx.responses.get(CONFIRM);
            let same = ctx.state == Some(state.as_str());
            match answer {
                Some(ans) if same => {
                    if ans["action"] != "accept" {
                        return done(
                            "Nothing written: the fixes were declined.",
                            json!({"written": [], "diff": ""}),
                        );
                    }
                    let picked: HashSet<usize> = ans["content"]["fixes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str()?.parse::<usize>().ok())
                        .collect();
                    let chosen: HashSet<(&str, String)> = r
                        .applied
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| picked.contains(&(i + 1)))
                        .map(|(_, f)| (f.rule, f.message.clone()))
                        .collect();
                    if chosen.is_empty() {
                        return done(
                            "Nothing written: no fix was selected.",
                            json!({"written": [], "diff": ""}),
                        );
                    }
                    // Verify the chosen fixes again on their own: a subset of a verified
                    // set is re-checked rather than assumed correct.
                    a.diagnostics
                        .retain(|d| chosen.contains(&(d.rule, d.message.clone())));
                    crate::fix::run(&root, &config, &opts, &a, false)
                }
                _ => {
                    let message = if answer.is_some() {
                        "The verified fixes changed since you were asked. Which fixes should rosfix write?"
                    } else {
                        "rosfix verified these fixes (each removes its finding and adds none). Which should it write?"
                    };
                    let options: Vec<Value> = labels
                        .iter()
                        .enumerate()
                        .map(|(i, l)| json!({"const": (i + 1).to_string(), "title": l}))
                        .collect();
                    let all: Vec<String> = (1..=labels.len()).map(|i| i.to_string()).collect();
                    return Ok(Reply::Ask {
                        requests: json!({CONFIRM: {
                            "method": "elicitation/create",
                            "params": {
                                "mode": "form",
                                "message": message,
                                "requestedSchema": {
                                    "type": "object",
                                    "properties": {"fixes": {
                                        "type": "array",
                                        "title": "Fixes to write",
                                        "minItems": 0,
                                        "maxItems": labels.len(),
                                        "items": {"anyOf": options},
                                        "default": all,
                                    }},
                                    "required": ["fixes"],
                                }
                            }
                        }}),
                        state,
                    });
                }
            }
        };
        let diff = crate::fix::unified_diff(&r);
        if r.files.is_empty() {
            return done("No verified fixes.", json!({"written": [], "diff": ""}));
        }
        let written: Vec<String> = r
            .files
            .keys()
            .map(|p| {
                r.rel_paths
                    .get(p)
                    .cloned()
                    .unwrap_or_else(|| p.display().to_string())
            })
            .collect();
        let n = crate::fix::write(&r).map_err(|e| e.to_string())?;
        done(
            format!("Wrote {n} file(s):\n\n{diff}"),
            json!({"written": written, "diff": diff}),
        )
    }

    fn resources() -> Value {
        let mut v = vec![json!({
            "uri": "rosfix://rules",
            "name": "rules",
            "title": "rosfix rules",
            "description": "Every rosfix rule: ID, name, agent, severity and summary",
            "mimeType": "text/markdown"
        })];
        for t in crate::docs::TOPICS {
            v.push(json!({
                "uri": format!("rosfix://docs/{}", t.0),
                "name": format!("docs/{}", t.0),
                "description": t.1,
                "mimeType": "text/markdown"
            }));
        }
        Value::Array(v)
    }

    fn read(uri: &str) -> Result<String, String> {
        if uri == "rosfix://rules" {
            let mut s = String::from(
                "| rule | name | agent | severity | summary |\n|---|---|---|---|---|\n",
            );
            for r in crate::rules::RULES {
                s.push_str(&format!(
                    "| {} | {} | {} | {} | {} |\n",
                    r.id,
                    r.name,
                    r.agent,
                    r.severity.as_str(),
                    r.summary
                ));
            }
            return Ok(s);
        }
        match uri.strip_prefix("rosfix://docs/") {
            Some(topic) => crate::docs::render(Some(topic)),
            None => Err(format!("unknown resource `{uri}`")),
        }
    }

    fn capabilities() -> Value {
        json!({"tools": {}, "resources": {}, "prompts": {}})
    }

    /// The prompts: workflows a user picks in the client. Each is one message that tells the
    /// model which tools to call, in which order, and what not to do.
    fn prompts() -> Value {
        let arg = |name: &str, description: &str, required: bool| json!({"name": name, "description": description, "required": required});
        let path = arg(
            "path",
            "Workspace or package directory; default: the server's workspace",
            false,
        );
        json!([
            {
                "name": "review_workspace",
                "title": "Review a ROS 2 workspace",
                "description": "Check the workspace, explain the errors and warnings, and propose verified fixes.",
                "arguments": [path],
            },
            {
                "name": "fix_finding",
                "title": "Fix one finding",
                "description": "Explain the findings of one rule and fix them, verifying any hand-written edit first.",
                "arguments": [
                    arg("rule", "Rule ID, for example P003", true),
                    arg("file", "Only findings in this file (part of its path)", false),
                    path,
                ],
            },
            {
                "name": "trace_parameter",
                "title": "Trace a parameter",
                "description": "Find where a node's parameter value comes from and why it may not be the one in effect.",
                "arguments": [
                    arg("node", "Node name, for example /robot/controller or controller", true),
                    arg("param", "Parameter name; default: all of the node's parameters", false),
                    path,
                ],
            },
            {
                "name": "explain_log",
                "title": "Explain a runtime log",
                "description": "Match the errors of a ROS 2 log (launch output, a crash) with the static findings that cause them.",
                "arguments": [arg("log", "The log text", true), path],
            },
            {
                "name": "plan_migration",
                "title": "Plan a distribution migration",
                "description": "List what moving the workspace to another ROS distribution would break, and how to fix it.",
                "arguments": [
                    arg("to", "Target distribution, for example jazzy", true),
                    arg("from", "Current distribution; default: rosfix.toml or ROS_DISTRO", false),
                    path,
                ],
            },
        ])
    }

    /// The messages of prompt `name` with its `args` (strings by argument name).
    fn prompt(name: &str, args: &Value) -> Result<Value, String> {
        let get = |k: &str| args[k].as_str().map(str::trim).filter(|s| !s.is_empty());
        let need =
            |k: &str| get(k).ok_or_else(|| format!("prompt `{name}` needs the argument `{k}`"));
        let ws = get("path").map_or("the server's workspace".to_string(), |p| {
            format!("the workspace at `{p}` (pass `path: \"{p}\"` to each tool)")
        });
        const VERIFY: &str = "Do not edit files without first passing the edit to `verify_edit` and \
             checking that it fixes the finding and introduces none.";
        let (description, text) = match name {
            "review_workspace" => (
                "Review a ROS 2 workspace",
                format!(
                    "Review {ws} with rosfix.\n\n\
                     1. Call `check`. Group the findings by severity: errors first, then warnings; \
                     mention notes only by count.\n\
                     2. For each rule with errors or warnings, call `explain_finding` with that \
                     rule, and say in one or two sentences what fails at runtime and why.\n\
                     3. Call `fix_preview` and list the verified fixes it offers.\n\
                     4. For findings without a verified fix, propose an edit and check it with \
                     `verify_edit`.\n\n{VERIFY}"
                ),
            ),
            "fix_finding" => {
                let rule = need("rule")?;
                let only =
                    get("file").map_or(String::new(), |f| format!(" in files matching `{f}`"));
                (
                    "Fix one finding",
                    format!(
                        "Fix the rosfix findings of rule {rule}{only} in {ws}.\n\n\
                         1. Call `explain_finding` with `rule: \"{rule}\"`{}. Read the \
                         explanation and the verified fix, if there is one.\n\
                         2. If rosfix has a verified fix, show it and explain it.\n\
                         3. Otherwise write the smallest edit that removes the cause, pass it to \
                         `verify_edit`, and change it until the finding is fixed and nothing new \
                         is introduced.\n\n{VERIFY}",
                        get("file").map_or(String::new(), |f| format!(" and `file: \"{f}\"`"))
                    ),
                )
            }
            "trace_parameter" => {
                let node = need("node")?;
                let param = get("param");
                let which = param.map_or("the parameters".to_string(), |p| {
                    format!("the parameter `{p}`")
                });
                (
                    "Trace a parameter",
                    format!(
                        "Find where {which} of node `{node}` in {ws} get their value.\n\n\
                         1. Call `why` with `node: \"{node}\"`{}. It lists the declaration and \
                         every file or launch value that sets it, and which one wins.\n\
                         2. Call `node` with `name: \"{node}\"` for the node's findings.\n\
                         3. Explain which value is in effect and why. If a value is ignored (a \
                         misspelled key, a wrong node name or namespace, a type mismatch), say \
                         which finding reports it and how to fix it.\n\n{VERIFY}",
                        param.map_or(String::new(), |p| format!(" and `param: \"{p}\"`"))
                    ),
                )
            }
            "explain_log" => {
                let log = need("log")?;
                (
                    "Explain a runtime log",
                    format!(
                        "Explain the errors in this ROS 2 log from {ws}.\n\n\
                         1. Call `triage_log` with the log below as `log`.\n\
                         2. For each error it matches with a static finding, explain the cause \
                         and the fix (`explain_finding` gives the verified fix).\n\
                         3. Say which errors rosfix could not explain.\n\n{VERIFY}\n\n\
                         Log:\n```\n{log}\n```"
                    ),
                )
            }
            "plan_migration" => {
                let to = need("to")?;
                let from = get("from");
                (
                    "Plan a distribution migration",
                    format!(
                        "Plan moving {ws} to ROS {to}{}.\n\n\
                         1. Call `migrate` with `to: \"{to}\"`{}.\n\
                         2. Group what it reports by package and explain each change: renamed \
                         or removed parameters, plugins and launch arguments.\n\
                         3. Propose the edits in order, checking each with `verify_edit`.\n\n{VERIFY}",
                        from.map_or(String::new(), |f| format!(" from {f}")),
                        from.map_or(String::new(), |f| format!(" and `from: \"{f}\"`"))
                    ),
                )
            }
            _ => return Err(format!("unknown prompt `{name}`")),
        };
        Ok(json!({
            "description": description,
            "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
        }))
    }

    fn server_info() -> Value {
        json!({"name": "rosfix", "title": "rosfix", "version": env!("CARGO_PKG_VERSION"), "description": "Static checks for ROS 2 launch, parameter and package files"})
    }

    /// Checks the `_meta` of a 2026-07-28 request.
    fn check_meta(meta: &Value) -> Result<(), RpcError> {
        let asked = meta[META_VERSION].as_str().unwrap_or_default();
        if !MODERN.contains(&asked) {
            let supported: Vec<&str> = MODERN.iter().chain(LEGACY).copied().collect();
            return Err((
                UNSUPPORTED_VERSION,
                "Unsupported protocol version".into(),
                Some(json!({"supported": supported, "requested": asked})),
            ));
        }
        if !meta[META_CAPS].is_object() {
            return Err((INVALID_PARAMS, format!("`_meta` lacks `{META_CAPS}`"), None));
        }
        Ok(())
    }

    fn dispatch(&self, method: &str, p: &Value, ctx: &Ctx) -> Result<Value, RpcError> {
        let cacheable = |mut v: Value| {
            if ctx.modern {
                v["ttlMs"] = json!(TTL_MS);
                v["cacheScope"] = json!("public");
            }
            v
        };
        match method {
            "initialize" => {
                let asked = p["protocolVersion"].as_str().unwrap_or_default();
                let v = LEGACY.iter().find(|v| **v == asked).unwrap_or(&LEGACY[0]);
                Ok(json!({
                    "protocolVersion": v,
                    "capabilities": Self::capabilities(),
                    "serverInfo": Self::server_info(),
                    "instructions": INSTRUCTIONS,
                }))
            }
            "server/discover" => {
                let supported: Vec<&str> = MODERN.iter().chain(LEGACY).copied().collect();
                Ok(json!({
                    "resultType": "complete",
                    "supportedVersions": supported,
                    "capabilities": Self::capabilities(),
                    "instructions": INSTRUCTIONS,
                    "ttlMs": TTL_MS,
                    "cacheScope": "public",
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(cacheable(
                json!({"tools": tools(self.allow_write, ctx.can_ask)}),
            )),
            "tools/call" => {
                let name = p["name"].as_str().unwrap_or_default();
                let offered = tools(self.allow_write, ctx.can_ask);
                let known = offered
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|t| t["name"] == name);
                // `fix_apply` explains how to turn writing on, so it is always callable.
                if !known && name != "fix_apply" {
                    return Err((INVALID_PARAMS, format!("unknown tool `{name}`"), None));
                }
                let args = if p["arguments"].is_object() {
                    p["arguments"].clone()
                } else {
                    json!({})
                };
                // Tool failures are results the model can read, not protocol errors.
                Ok(match self.call(name, &args, ctx) {
                    Ok(Reply::Done { text, data }) => json!({
                        "content": [{"type": "text", "text": text}],
                        "structuredContent": data,
                        "isError": false,
                    }),
                    Ok(Reply::Ask { requests, state }) => json!({
                        "resultType": "input_required",
                        "inputRequests": requests,
                        "requestState": state,
                    }),
                    Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                })
            }
            "prompts/list" => Ok(cacheable(json!({"prompts": Self::prompts()}))),
            "prompts/get" => {
                let name = p["name"].as_str().unwrap_or_default();
                Self::prompt(name, &p["arguments"]).map_err(|e| (INVALID_PARAMS, e, None))
            }
            "resources/list" => Ok(cacheable(json!({"resources": Self::resources()}))),
            "resources/read" => {
                let uri = p["uri"].as_str().unwrap_or_default();
                match Self::read(uri) {
                    Ok(s) => Ok(cacheable(
                        json!({"contents": [{"uri": uri, "mimeType": "text/markdown", "text": s}]}),
                    )),
                    Err(e) => Err((
                        if ctx.modern {
                            INVALID_PARAMS
                        } else {
                            LEGACY_NOT_FOUND
                        },
                        e,
                        Some(json!({"uri": uri})),
                    )),
                }
            }
            _ => Err((
                METHOD_NOT_FOUND,
                format!("method not found: {method}"),
                None,
            )),
        }
    }

    /// The response to one message, or None for a notification.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id")?.clone();
        let method = msg["method"].as_str().unwrap_or_default();
        let p = &msg["params"];
        let meta = &p["_meta"];
        let modern = meta.get(META_VERSION).is_some();
        let elicitation = &meta[META_CAPS]["elicitation"];
        let ctx = Ctx {
            modern,
            can_ask: modern
                && elicitation
                    .as_object()
                    .is_some_and(|e| e.is_empty() || e.contains_key("form")),
            responses: &p["inputResponses"],
            state: p["requestState"].as_str(),
        };
        // `server/discover` is also a probe, answered without a version.
        let checked = if modern && method != "server/discover" {
            Self::check_meta(meta)
        } else {
            Ok(())
        };
        let result = checked.and_then(|()| self.dispatch(method, p, &ctx));
        Some(match result {
            Ok(mut r) => {
                if modern || method == "server/discover" {
                    if r.get("resultType").is_none() {
                        r["resultType"] = json!("complete");
                    }
                    r["_meta"] = json!({META_SERVER: Self::server_info()});
                }
                json!({"jsonrpc": "2.0", "id": id, "result": r})
            }
            Err((code, m, data)) => {
                let mut e = json!({"code": code, "message": m});
                if let Some(d) = data {
                    e["data"] = d;
                }
                json!({"jsonrpc": "2.0", "id": id, "error": e})
            }
        })
    }

    pub fn serve(&self, input: &mut impl BufRead, out: &mut impl Write) {
        let mut line = String::new();
        loop {
            line.clear();
            match input.read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(m) => self.handle(&m),
                Err(e) => Some(
                    json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}),
                ),
            };
            if let Some(r) = reply {
                let _ = writeln!(out, "{r}");
                let _ = out.flush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_reuse_the_last_analysis_and_still_see_edits() {
        let dir = tempfile::tempdir().unwrap();
        let files: &[(&str, &str)] = &[
            (
                "demo/package.xml",
                "<package format=\"3\">\n  <name>demo</name>\n  <depend>rclcpp</depend>\n</package>\n",
            ),
            (
                "demo/CMakeLists.txt",
                "project(demo)\nfind_package(rclcpp REQUIRED)\nadd_executable(talker src/talker.cpp)\ninstall(TARGETS talker DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch config DESTINATION share/${PROJECT_NAME})\nament_package()\n",
            ),
            (
                "demo/src/talker.cpp",
                "#include <rclcpp/rclcpp.hpp>\nclass Talker : public rclcpp::Node {\npublic:\n  Talker() : Node(\"talker\") {\n    declare_parameter(\"rate\", 1.0);\n  }\n};\n",
            ),
            (
                "demo/config/talker.yaml",
                "talker:\n  ros__parameters:\n    rate: 2\n",
            ),
            (
                "demo/launch/demo.launch.xml",
                "<launch>\n  <node pkg=\"demo\" exec=\"talker\">\n    <param from=\"$(find-pkg-share demo)/config/talker.yaml\"/>\n  </node>\n</launch>\n",
            ),
        ];
        for (rel, text) in files {
            let p = dir.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let root = dir.path().to_path_buf();
        let prep = |_: Option<&str>| Ok((root.clone(), Config::default(), Options::default()));
        let server = Server::new(&prep, false);
        let rules = || {
            let r = server
                .handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "check", "arguments": {}}}))
                .unwrap();
            let mut v: Vec<String> = r["result"]["structuredContent"]["diagnostics"]
                .as_array()
                .unwrap()
                .iter()
                .map(|d| d["rule"].as_str().unwrap().to_string())
                .collect();
            v.sort();
            v
        };
        let fresh = || {
            let a = engine::analyze(&root, &Config::default(), &Options::default());
            let mut v: Vec<String> = a.diagnostics.iter().map(|d| d.rule.to_string()).collect();
            v.sort();
            v
        };
        let first = rules();
        assert!(first.iter().any(|r| r == "P004"), "{first:?}");
        assert!(server.reuse.lock().unwrap().is_some());
        // The second call reuses the first one's state and finds the same.
        assert_eq!(rules(), first);
        // An edit between calls is seen, and matches a fresh analysis.
        let yaml = root.join("demo/config/talker.yaml");
        std::fs::write(&yaml, "talker:\n  ros__parameters:\n    rate: 2.0\n").unwrap();
        let fixed = rules();
        assert!(!fixed.iter().any(|r| r == "P004"), "{fixed:?}");
        assert_eq!(fixed, fresh());
        std::fs::write(&yaml, "talker:\n  ros__parameters:\n    rate: 2\n").unwrap();
        assert_eq!(rules(), first);
        // A new file changes the file set: everything is recomputed, still the same answer.
        std::fs::write(root.join("demo/config/other.yaml"), "x: 1\n").unwrap();
        assert_eq!(rules(), fresh());
    }
}
