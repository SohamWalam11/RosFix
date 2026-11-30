//! `rosfix mcp`: a Model Context Protocol server over stdio, so an AI assistant can query
//! the analysis (findings, rules, parameter provenance, launch graph) and preview or apply
//! the fixes rosfix has verified.
//!
//! Messages are JSON-RPC 2.0, one per line (the MCP stdio transport). Writing to the
//! workspace is off unless the server was started with `--allow-write`, and even then only
//! verified fixes are written: the same re-analysis `rosfix fix` does. Nothing here uses
//! the network.

use crate::config::Config;
use crate::engine::{self, Analysis, Options};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;

/// Protocol versions this server speaks, newest first.
const VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Resolves a tool's `path` argument (None: the server's workspace) to what an analysis
/// needs. The command line owns configuration loading, so it supplies this.
pub type Prepare<'a> = dyn Fn(Option<&str>) -> Result<(PathBuf, Config, Options), String> + 'a;

pub struct Server<'a> {
    pub prepare: &'a Prepare<'a>,
    pub allow_write: bool,
}

fn tools(allow_write: bool) -> Value {
    let path = json!({"type": "string", "description": "Workspace or package directory; default: the server's workspace"});
    let mut t = vec![
        json!({
            "name": "check",
            "description": "Analyse a ROS 2 workspace and return every finding as JSON: rule, severity, message, file and line, help, and a fix when rosfix has one.",
            "inputSchema": {"type": "object", "properties": {
                "path": path,
                "rule": {"type": "string", "description": "Only findings of this rule, for example P003"}
            }},
            "annotations": {"readOnlyHint": true}
        }),
        json!({
            "name": "explain",
            "description": "Explain one rosfix rule: what it detects, why ROS 2 fails silently, and how to fix it.",
            "inputSchema": {"type": "object", "properties": {"rule": {"type": "string", "description": "Rule ID, for example P003"}}, "required": ["rule"]},
            "annotations": {"readOnlyHint": true}
        }),
        json!({
            "name": "why",
            "description": "Where a node's parameters come from: the declaration, every file or launch value that sets them, and which value wins.",
            "inputSchema": {"type": "object", "properties": {
                "node": {"type": "string", "description": "Fully qualified node name (/ns/name) or its name"},
                "param": {"type": "string", "description": "Only this parameter"},
                "path": path
            }, "required": ["node"]},
            "annotations": {"readOnlyHint": true}
        }),
        json!({
            "name": "graph",
            "description": "The resolved launch graph: launched nodes with their names, namespaces and remappings, and the topics that connect them.",
            "inputSchema": {"type": "object", "properties": {
                "path": path,
                "format": {"type": "string", "enum": ["text", "json", "mermaid"], "description": "Default: json"}
            }},
            "annotations": {"readOnlyHint": true}
        }),
        json!({
            "name": "fix_preview",
            "description": "The fixes rosfix has verified (each re-analysed: it removes its finding and adds none), as a unified diff. Writes nothing.",
            "inputSchema": {"type": "object", "properties": {"path": path}},
            "annotations": {"readOnlyHint": true}
        }),
    ];
    if allow_write {
        t.push(json!({
            "name": "fix_apply",
            "description": "Write the verified fixes that fix_preview shows to the workspace. Returns the files changed.",
            "inputSchema": {"type": "object", "properties": {"path": path}},
            "annotations": {"readOnlyHint": false, "destructiveHint": false, "idempotentHint": true}
        }));
    }
    Value::Array(t)
}

fn text(s: String) -> Value {
    json!({"content": [{"type": "text", "text": s}], "isError": false})
}

fn tool_error(s: String) -> Value {
    json!({"content": [{"type": "text", "text": s}], "isError": true})
}

impl Server<'_> {
    fn analyze(&self, args: &Value) -> Result<(PathBuf, Config, Options, Analysis), String> {
        let (root, config, mut opts) = (self.prepare)(args["path"].as_str())?;
        // Fix verification re-analyses; keep parsed facts so only patched files are parsed.
        opts.cache = Some(Default::default());
        let a = engine::analyze(&root, &config, &opts);
        Ok((root, config, opts, a))
    }

    fn call(&self, name: &str, args: &Value) -> Result<String, String> {
        match name {
            "check" => {
                let (_, _, _, mut a) = self.analyze(args)?;
                if let Some(r) = args["rule"].as_str() {
                    a.diagnostics.retain(|d| d.rule.eq_ignore_ascii_case(r));
                }
                Ok(crate::report::json(&a))
            }
            "explain" => {
                let id = args["rule"].as_str().ok_or("`rule` is required")?;
                let r = crate::rules::find(&id.to_ascii_uppercase()).ok_or_else(|| {
                    format!("no rule `{id}`; the check tool's findings name them")
                })?;
                Ok(format!(
                    "{} {} ({}, agent {})\n\n{}\n\n{}",
                    r.id,
                    r.name,
                    r.severity.as_str(),
                    r.agent,
                    r.summary,
                    r.explanation
                ))
            }
            "why" => {
                let node = args["node"].as_str().ok_or("`node` is required")?;
                let (_, _, _, a) = self.analyze(args)?;
                let reports = crate::why::why(&a, node, args["param"].as_str());
                if reports.is_empty() {
                    return Err(format!("no launched node matches `{node}`"));
                }
                Ok(serde_json::to_string_pretty(&reports).unwrap_or_default())
            }
            "graph" => {
                let (_, _, _, a) = self.analyze(args)?;
                Ok(match args["format"].as_str().unwrap_or("json") {
                    "text" => crate::report::graph(&a),
                    "mermaid" => crate::report::graph_mermaid(&a),
                    _ => crate::report::graph_json(&a),
                })
            }
            "fix_preview" | "fix_apply" => {
                if name == "fix_apply" && !self.allow_write {
                    return Err(
                        "writing is off; start the server with `rosfix mcp --allow-write`".into(),
                    );
                }
                let (root, config, opts, a) = self.analyze(args)?;
                let r = crate::fix::run(&root, &config, &opts, &a, false);
                let diff = crate::fix::unified_diff(&r);
                if diff.is_empty() {
                    return Ok("No verified fixes.".into());
                }
                if name == "fix_preview" {
                    return Ok(diff);
                }
                let n = crate::fix::write(&r).map_err(|e| e.to_string())?;
                Ok(format!("Wrote {n} file(s):\n\n{diff}"))
            }
            _ => Err(format!("unknown tool `{name}`")),
        }
    }

    fn resources() -> Value {
        let mut v = vec![json!({
            "uri": "rosfix://rules",
            "name": "rules",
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

    /// The response to one message, or None for a notification.
    pub fn handle(&self, msg: &Value) -> Option<Value> {
        let id = msg.get("id")?.clone();
        let method = msg["method"].as_str().unwrap_or_default();
        let p = &msg["params"];
        let result = match method {
            "initialize" => {
                let asked = p["protocolVersion"].as_str().unwrap_or_default();
                let v = VERSIONS
                    .iter()
                    .find(|v| **v == asked)
                    .unwrap_or(&VERSIONS[0]);
                Ok(json!({
                    "protocolVersion": v,
                    "capabilities": {"tools": {}, "resources": {}},
                    "serverInfo": {"name": "rosfix", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": "rosfix finds ROS 2 misconfigurations that fail silently. Call `check` on a workspace first; `explain` a rule, `why` a parameter, and use `fix_preview` before changing files yourself: its fixes are verified."
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools(self.allow_write)})),
            "tools/call" => {
                let name = p["name"].as_str().unwrap_or_default();
                let args = if p["arguments"].is_object() {
                    p["arguments"].clone()
                } else {
                    json!({})
                };
                // Tool failures are results the model can read, not protocol errors.
                Ok(match self.call(name, &args) {
                    Ok(s) => text(s),
                    Err(e) => tool_error(e),
                })
            }
            "resources/list" => Ok(json!({"resources": Self::resources()})),
            "resources/read" => {
                let uri = p["uri"].as_str().unwrap_or_default();
                Self::read(uri).map(|s| {
                    json!({"contents": [{"uri": uri, "mimeType": "text/markdown", "text": s}]})
                })
                .map_err(|e| (-32002, e))
            }
            _ => Err((-32601, format!("method not found: {method}"))),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, m)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}})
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
