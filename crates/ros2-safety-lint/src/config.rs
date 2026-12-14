//! `rosfix.toml` configuration.
//!
//! ```toml
//! ignore = ["third_party/**"]          # extra paths to skip (globs, relative to root)
//! test_paths = ["**/test/**"]          # executor rules skip these
//! external_topics = ["/scan"]          # published/subscribed outside the workspace
//! fail_on = "warning"                  # exit code 1 at/above this severity
//!
//! [rules]
//! P003 = "off"        # or "info" | "warning" | "error" | "on"
//!
//! [[plugins]]                          # needs the `plugins` feature; see docs/PLUGINS.md
//! path = "tools/no_hardcoded_ip.wasm"  # relative to the workspace root
//! kinds = ["launch_py", "param_yaml"]  # files the plugin receives (default: all)
//! timeout_ms = 10000                   # optional limits
//! options = { allow = ["10.0.0."] }    # settings passed to the plugin
//! include = ["params", "manifests"]    # also send parsed parameter files / manifests
//! rules = { hardcoded-ipv4 = "off" }   # per plugin rule settings
//! allow_fixes = false                  # true: `fix --write` may apply its verified fixes
//! cache = true                         # false: run it every time, even on the same input
//!
//! [[custom_rules]]                     # a rule without code; findings are W004
//! id = "sim-time"
//! node_requires_param = "use_sim_time" # or: pattern (+ kinds, allow), node_forbids_param
//!                                      # (+ value), topic_name, node_name, package_requires,
//!                                      # package_requires_file, launch_requires_arg,
//!                                      # topic_qos (+ reliability, durability),
//!                                      # param_range (+ min, max)
//! packages = ["nav"]                   # optional: also paths = [globs], executables = [...]
//! message = "`{node}` must set `{param}`"
//! ```

use crate::rules::{self, Severity};
use crate::workspace::FileKind;
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct RawConfig {
    pub ignore: Vec<String>,
    pub test_paths: Option<Vec<String>>,
    pub external_topics: Vec<String>,
    pub fail_on: Option<String>,
    pub rules: HashMap<String, String>,
    /// ROS distribution of this workspace (humble, jazzy, kilted, rolling).
    pub distro: Option<String>,
    /// Allow allowlisted web lookups when no local knowledge explains a finding.
    pub online: bool,
    /// Optional self-hosted SearXNG instance used by online lookups.
    pub searxng_url: Option<String>,
    /// WebAssembly rule plugins.
    pub plugins: Vec<RawPlugin>,
    /// Rules written in rosfix.toml itself (no plugin needed).
    pub custom_rules: Vec<RawCustomRule>,
    /// Shared configurations this one builds on (applied first; see `load_layers`).
    pub extends: Vec<String>,
}

/// One `[[custom_rules]]` entry as written in rosfix.toml: an id, a message, and exactly
/// one check.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct RawCustomRule {
    pub id: String,
    pub message: Option<String>,
    pub help: Option<String>,
    pub severity: Option<String>,
    /// Check: a regular expression over the text of `kinds` files.
    pub pattern: Option<String>,
    pub kinds: Vec<String>,
    /// Regular expressions; a `pattern` match that matches one of these is not reported.
    pub allow: Vec<String>,
    /// Check: every launched node sets this parameter.
    pub node_requires_param: Option<String>,
    /// Check: no launched node sets this parameter (to `value`, when given).
    pub node_forbids_param: Option<String>,
    pub value: Option<toml::Value>,
    /// Check: every topic name matches this regular expression.
    pub topic_name: Option<String>,
    /// Check: every node name matches this regular expression.
    pub node_name: Option<String>,
    /// Check: every workspace package declares a dependency on this package.
    pub package_requires: Option<String>,
    /// Check: every launch file run as a root declares this launch argument.
    pub launch_requires_arg: Option<String>,
    /// Check: endpoints on topics matching this regular expression use the QoS given by
    /// `reliability` and/or `durability`.
    pub topic_qos: Option<String>,
    pub reliability: Option<String>,
    pub durability: Option<String>,
    /// Check: numeric parameters whose name matches this regular expression lie within
    /// `min` and/or `max`.
    pub param_range: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Check: every workspace package contains this file (relative to the package).
    pub package_requires_file: Option<String>,
    /// Only report in files matching one of these globs (relative to the workspace root).
    pub paths: Vec<String>,
    /// Only report in these packages.
    pub packages: Vec<String>,
    /// Only check nodes started from these executables (node, topic and parameter checks).
    pub executables: Vec<String>,
    /// For `pattern`: replace each match with this text (`$1`, `${name}` insert groups).
    pub replace: Option<String>,
    /// Let `fix --write` apply `replace` (after the usual verification).
    pub autofix: bool,
}

/// A validated `[[custom_rules]]` entry.
#[derive(Debug, Clone)]
pub struct CustomRule {
    pub id: String,
    /// Message template; `{match}`, `{node}`, `{param}`, `{value}`, `{topic}` and
    /// `{package}` are filled in.
    pub message: String,
    pub help: Option<String>,
    pub severity: Severity,
    pub check: CustomCheck,
    /// Where findings may be reported (`paths`, `packages`); `None` = everywhere.
    pub paths: Option<GlobSet>,
    pub packages: Vec<String>,
    /// Nodes the node checks apply to, by executable; empty = all.
    pub executables: Vec<String>,
}

impl CustomRule {
    /// Whether the rule applies to nodes started from `exec`.
    pub fn applies_to_node(&self, exec: Option<&str>) -> bool {
        self.executables.is_empty() || exec.is_some_and(|e| self.executables.iter().any(|x| x == e))
    }
}

#[derive(Debug, Clone)]
pub enum CustomCheck {
    Pattern {
        regex: regex::Regex,
        kinds: Vec<FileKind>,
        allow: Vec<regex::Regex>,
        /// Replacement template for a fix, and whether `fix --write` may apply it.
        replace: Option<(String, bool)>,
    },
    NodeRequiresParam(String),
    NodeForbidsParam {
        name: String,
        value: Option<serde_json::Value>,
    },
    TopicName(regex::Regex),
    NodeName(regex::Regex),
    PackageRequires(String),
    LaunchRequiresArg(String),
    TopicQos {
        topic: regex::Regex,
        reliability: Option<crate::facts::Reliability>,
        durability: Option<crate::facts::Durability>,
    },
    ParamRange {
        name: regex::Regex,
        min: Option<f64>,
        max: Option<f64>,
    },
    PackageRequiresFile(String),
}

impl CustomCheck {
    /// Checks that look at launched nodes (and so honour `executables`).
    fn is_node_check(&self) -> bool {
        matches!(
            self,
            CustomCheck::NodeRequiresParam(_)
                | CustomCheck::NodeForbidsParam { .. }
                | CustomCheck::TopicName(_)
                | CustomCheck::NodeName(_)
                | CustomCheck::TopicQos { .. }
                | CustomCheck::ParamRange { .. }
        )
    }
}

const CHECKS: &str = "`pattern`, `node_requires_param`, `node_forbids_param`, `topic_name`, \
     `node_name`, `package_requires`, `launch_requires_arg`, `topic_qos`, `param_range`, \
     `package_requires_file`";

fn custom_rules(raw: &[RawCustomRule]) -> Result<Vec<CustomRule>, String> {
    let mut out: Vec<CustomRule> = Vec::new();
    for r in raw {
        let id = r.id.trim();
        if id.is_empty()
            || id.len() > 64
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(format!(
                "custom rule id `{id}` must be 1-64 characters of A-Z, a-z, 0-9, `_`, `-`, `.`"
            ));
        }
        if out.iter().any(|o| o.id == id) {
            return Err(format!("two [[custom_rules]] have the id `{id}`"));
        }
        let re = |what: &str, s: &str| {
            regex::Regex::new(s).map_err(|e| {
                format!("custom rule `{id}`: `{what}` is not a valid regular expression: {e}")
            })
        };
        let checks = [
            r.pattern.is_some(),
            r.node_requires_param.is_some(),
            r.node_forbids_param.is_some(),
            r.topic_name.is_some(),
            r.node_name.is_some(),
            r.package_requires.is_some(),
            r.launch_requires_arg.is_some(),
            r.topic_qos.is_some(),
            r.param_range.is_some(),
            r.package_requires_file.is_some(),
        ]
        .iter()
        .filter(|b| **b)
        .count();
        if checks != 1 {
            return Err(format!(
                "custom rule `{id}` must set exactly one of {CHECKS}"
            ));
        }
        let only = |set: bool, keys: &str, check: &str| -> Result<(), String> {
            if set {
                Err(format!(
                    "custom rule `{id}`: {keys} only apply to `{check}`"
                ))
            } else {
                Ok(())
            }
        };
        only(
            r.pattern.is_none()
                && (!r.kinds.is_empty() || !r.allow.is_empty() || r.replace.is_some() || r.autofix),
            "`kinds`, `allow`, `replace` and `autofix`",
            "pattern",
        )?;
        only(
            r.topic_qos.is_none() && (r.reliability.is_some() || r.durability.is_some()),
            "`reliability` and `durability`",
            "topic_qos",
        )?;
        only(
            r.param_range.is_none() && (r.min.is_some() || r.max.is_some()),
            "`min` and `max`",
            "param_range",
        )?;
        if r.autofix && r.replace.is_none() {
            return Err(format!("custom rule `{id}`: `autofix` needs `replace`"));
        }
        if r.node_forbids_param.is_none() && r.value.is_some() {
            return Err(format!(
                "custom rule `{id}`: `value` only applies to `node_forbids_param`"
            ));
        }
        let (check, default_message) = if let Some(p) = &r.pattern {
            let kinds = r
                .kinds
                .iter()
                .map(|k| {
                    FileKind::parse(k)
                        .ok_or_else(|| format!("custom rule `{id}`: unknown file kind `{k}`"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let allow = r
                .allow
                .iter()
                .map(|a| re("allow", a))
                .collect::<Result<Vec<_>, _>>()?;
            (
                CustomCheck::Pattern {
                    regex: re("pattern", p)?,
                    kinds,
                    allow,
                    replace: r.replace.clone().map(|t| (t, r.autofix)),
                },
                "`{match}` matches a forbidden pattern",
            )
        } else if let Some(p) = &r.node_requires_param {
            (
                CustomCheck::NodeRequiresParam(p.clone()),
                "node `{node}` does not set `{param}`",
            )
        } else if let Some(p) = &r.node_forbids_param {
            let value =
                match &r.value {
                    None => None,
                    Some(v) => Some(serde_json::to_value(v).map_err(|e| {
                        format!("custom rule `{id}`: `value` cannot be compared: {e}")
                    })?),
                };
            (
                CustomCheck::NodeForbidsParam {
                    name: p.clone(),
                    value,
                },
                "node `{node}` sets `{param}` to {value}",
            )
        } else if let Some(p) = &r.topic_name {
            (
                CustomCheck::TopicName(re("topic_name", p)?),
                "topic `{topic}` does not follow the naming rule",
            )
        } else if let Some(p) = &r.node_name {
            (
                CustomCheck::NodeName(re("node_name", p)?),
                "node `{node}` does not follow the naming rule",
            )
        } else if let Some(p) = &r.package_requires {
            (
                CustomCheck::PackageRequires(p.clone()),
                "package `{package}` does not depend on `{param}`",
            )
        } else if let Some(a) = &r.launch_requires_arg {
            (
                CustomCheck::LaunchRequiresArg(a.clone()),
                "launch file does not declare the argument `{param}`",
            )
        } else if let Some(t) = &r.topic_qos {
            let reliability = match r.reliability.as_deref() {
                None => None,
                Some("reliable") => Some(crate::facts::Reliability::Reliable),
                Some("best_effort") => Some(crate::facts::Reliability::BestEffort),
                Some(x) => {
                    return Err(format!(
                        "custom rule `{id}`: reliability `{x}` is not reliable or best_effort"
                    ));
                }
            };
            let durability = match r.durability.as_deref() {
                None => None,
                Some("volatile") => Some(crate::facts::Durability::Volatile),
                Some("transient_local") => Some(crate::facts::Durability::TransientLocal),
                Some(x) => {
                    return Err(format!(
                        "custom rule `{id}`: durability `{x}` is not volatile or transient_local"
                    ));
                }
            };
            if reliability.is_none() && durability.is_none() {
                return Err(format!(
                    "custom rule `{id}`: `topic_qos` needs `reliability` and/or `durability`"
                ));
            }
            (
                CustomCheck::TopicQos {
                    topic: re("topic_qos", t)?,
                    reliability,
                    durability,
                },
                "`{node}` uses {value} QoS on `{topic}`",
            )
        } else if let Some(n) = &r.param_range {
            if r.min.is_none() && r.max.is_none() {
                return Err(format!(
                    "custom rule `{id}`: `param_range` needs `min` and/or `max`"
                ));
            }
            if let (Some(lo), Some(hi)) = (r.min, r.max)
                && lo > hi
            {
                return Err(format!("custom rule `{id}`: `min` is larger than `max`"));
            }
            (
                CustomCheck::ParamRange {
                    name: re("param_range", n)?,
                    min: r.min,
                    max: r.max,
                },
                "`{param}` is {value}, outside the allowed range",
            )
        } else {
            let f = r.package_requires_file.clone().unwrap_or_default();
            let clean = f.trim_matches('/').replace('\\', "/");
            if clean.is_empty() || clean.split('/').any(|c| c == "..") {
                return Err(format!(
                    "custom rule `{id}`: `package_requires_file` must be a path inside the package"
                ));
            }
            (
                CustomCheck::PackageRequiresFile(clean),
                "package `{package}` has no `{param}`",
            )
        };
        if !r.executables.is_empty() && !check.is_node_check() {
            return Err(format!(
                "custom rule `{id}`: `executables` only applies to checks on launched nodes"
            ));
        }
        let paths = if r.paths.is_empty() {
            None
        } else {
            let mut b = GlobSetBuilder::new();
            for g in &r.paths {
                b.add(Glob::new(g).map_err(|e| {
                    format!("custom rule `{id}`: `paths` entry `{g}` is not a valid glob: {e}")
                })?);
            }
            Some(
                b.build()
                    .map_err(|e| format!("custom rule `{id}`: `paths`: {e}"))?,
            )
        };
        let severity = match &r.severity {
            None => Severity::Warning,
            Some(s) => Severity::parse(s).ok_or_else(|| {
                format!("custom rule `{id}`: severity `{s}` is not info, warning or error")
            })?,
        };
        out.push(CustomRule {
            id: id.to_string(),
            message: r
                .message
                .clone()
                .filter(|m| !m.trim().is_empty())
                .unwrap_or_else(|| default_message.to_string()),
            help: r.help.clone(),
            severity,
            check,
            paths,
            packages: r.packages.clone(),
            executables: r.executables.clone(),
        });
    }
    Ok(out)
}

/// One `[[plugins]]` entry as written in rosfix.toml.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct RawPlugin {
    pub path: String,
    pub name: Option<String>,
    pub kinds: Vec<String>,
    pub fuel: Option<u64>,
    pub timeout_ms: Option<u64>,
    pub memory_mb: Option<u64>,
    pub sha256: Option<String>,
    /// Plugin-defined settings, passed to the plugin as `options`.
    pub options: Option<toml::Table>,
    /// Extra data the plugin receives: `params`, `manifests`.
    pub include: Vec<String>,
    /// Per-rule settings for the plugin's own rule ids: `off`, `info`, `warning`, `error`.
    pub rules: HashMap<String, String>,
    /// Let `--fix --write` apply the plugin's fixes (after verification).
    pub allow_fixes: bool,
    /// For a `.py` plugin: a Python runtime component to use instead of the released one.
    pub runtime: Option<String>,
    /// Reuse the plugin's output for the same module and input (default true).
    pub cache: Option<bool>,
    /// Where `rosfix plugin add` got the file (a catalog name, URL or `github:` source);
    /// `rosfix plugin update` fetches it again from there.
    pub source: Option<String>,
}

/// A validated WebAssembly rule plugin. Limits left unset use the plugin runner's defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginSpec {
    /// Shown in findings as `name/rule`.
    pub name: String,
    /// Module path relative to the workspace root (binary `.wasm` or text `.wat`).
    pub path: String,
    /// Files the plugin receives; empty means every workspace file.
    pub kinds: Vec<FileKind>,
    pub fuel: Option<u64>,
    pub timeout_ms: Option<u64>,
    pub memory_mb: Option<u64>,
    /// Expected SHA-256 of the module file (lowercase hex); a mismatch stops the plugin.
    pub sha256: Option<String>,
    /// `options` from rosfix.toml as a JSON object (`{}` when unset).
    pub options_json: String,
    /// Send the parsed parameter files (`include = ["params"]`).
    pub include_params: bool,
    /// Send the parsed package manifests (`include = ["manifests"]`).
    pub include_manifests: bool,
    /// Settings for the plugin's rule ids, sorted by id.
    pub rule_settings: Vec<(String, RuleSetting)>,
    /// Fixes from this plugin are safe fixes (applied by `--fix --write` once verified);
    /// otherwise they are shown as suggestions only.
    pub allow_fixes: bool,
    /// For a `.py` plugin, the Python runtime component to run it with (relative to the
    /// workspace root); `None` uses the runtime released with this rosfix.
    pub runtime: Option<String>,
    /// Reuse the output of an earlier run with the same module, input and limits.
    pub cache: bool,
}

impl PluginSpec {
    /// A Python source file run on the Python runtime, not a WebAssembly module.
    pub fn is_script(&self) -> bool {
        self.path.ends_with(".py")
    }
}

/// Largest `options` table, encoded as JSON.
const MAX_PLUGIN_OPTIONS_BYTES: usize = 64 * 1024;

/// Upper bounds for plugin limits set in rosfix.toml.
const MAX_PLUGIN_TIMEOUT_MS: u64 = 10 * 60 * 1000;
const MAX_PLUGIN_MEMORY_MB: u64 = 4096;

fn plugin_specs(raw: &[RawPlugin]) -> Result<Vec<PluginSpec>, String> {
    if !raw.is_empty() && !cfg!(feature = "plugins") {
        return Err(
            "rosfix.toml lists [[plugins]], but this rosfix was built without the \
                    `plugins` feature (install with `cargo install rosfix --features plugins`)"
                .into(),
        );
    }
    let mut out: Vec<PluginSpec> = Vec::new();
    for p in raw {
        let path = p.path.trim();
        if path.is_empty() {
            return Err("a [[plugins]] entry has no `path`".into());
        }
        let name = match &p.name {
            Some(n) => n.clone(),
            None => Path::new(path)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        };
        if name.is_empty()
            || name.len() > 64
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(format!(
                "plugin name `{name}` must be 1-64 characters of A-Z, a-z, 0-9, `_`, `-`, `.`"
            ));
        }
        if out.iter().any(|o| o.name == name) {
            return Err(format!(
                "two [[plugins]] entries are named `{name}`; set `name` on one of them"
            ));
        }
        let kinds = p
            .kinds
            .iter()
            .map(|k| {
                FileKind::parse(k)
                    .ok_or_else(|| format!("plugin `{name}`: unknown file kind `{k}`"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if p.fuel == Some(0) {
            return Err(format!("plugin `{name}`: `fuel` must be greater than 0"));
        }
        if let Some(t) = p.timeout_ms
            && (t == 0 || t > MAX_PLUGIN_TIMEOUT_MS)
        {
            return Err(format!(
                "plugin `{name}`: `timeout_ms` must be between 1 and {MAX_PLUGIN_TIMEOUT_MS}"
            ));
        }
        if let Some(m) = p.memory_mb
            && (m == 0 || m > MAX_PLUGIN_MEMORY_MB)
        {
            return Err(format!(
                "plugin `{name}`: `memory_mb` must be between 1 and {MAX_PLUGIN_MEMORY_MB}"
            ));
        }
        let sha256 = match &p.sha256 {
            None => None,
            Some(h) => {
                let h = h.trim().to_ascii_lowercase();
                if h.len() != 64 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Err(format!(
                        "plugin `{name}`: `sha256` must be 64 hexadecimal characters"
                    ));
                }
                Some(h)
            }
        };
        let options_json = match &p.options {
            None => "{}".to_string(),
            Some(table) => {
                let json = serde_json::to_string(table)
                    .map_err(|e| format!("plugin `{name}`: `options` cannot be encoded: {e}"))?;
                if json.len() > MAX_PLUGIN_OPTIONS_BYTES {
                    return Err(format!(
                        "plugin `{name}`: `options` is larger than {} KiB",
                        MAX_PLUGIN_OPTIONS_BYTES / 1024
                    ));
                }
                json
            }
        };
        let mut include_params = false;
        let mut include_manifests = false;
        for inc in &p.include {
            match inc.as_str() {
                "params" => include_params = true,
                "manifests" => include_manifests = true,
                other => {
                    return Err(format!(
                        "plugin `{name}`: unknown `include` value `{other}` (expected `params` or `manifests`)"
                    ));
                }
            }
        }
        let mut rule_settings = p
            .rules
            .iter()
            .map(|(id, v)| {
                let valid_id = !id.is_empty()
                    && id.len() <= 64
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
                if !valid_id {
                    return Err(format!("plugin `{name}`: rule id `{id}` is not valid"));
                }
                let setting = match v.as_str() {
                    "off" => RuleSetting::Off,
                    s => RuleSetting::On(Severity::parse(s).ok_or_else(|| {
                        format!(
                            "plugin `{name}`: rule `{id}` = `{s}`; expected off, info, warning or error"
                        )
                    })?),
                };
                Ok((id.clone(), setting))
            })
            .collect::<Result<Vec<_>, String>>()?;
        rule_settings.sort_by(|a, b| a.0.cmp(&b.0));
        let runtime = p
            .runtime
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        if runtime.is_some() && !path.ends_with(".py") {
            return Err(format!(
                "plugin `{name}`: `runtime` only applies to `.py` plugins"
            ));
        }
        out.push(PluginSpec {
            name,
            path: path.to_string(),
            kinds,
            fuel: p.fuel,
            timeout_ms: p.timeout_ms,
            memory_mb: p.memory_mb,
            sha256,
            options_json,
            include_params,
            include_manifests,
            rule_settings,
            allow_fixes: p.allow_fixes,
            runtime: runtime.map(str::to_owned),
            cache: p.cache.unwrap_or(true),
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleSetting {
    Off,
    On(Severity),
}

#[derive(Debug, Clone)]
pub struct Config {
    pub ignore: GlobSet,
    pub test_paths: GlobSet,
    pub external_topics: Vec<String>,
    pub fail_on: Severity,
    pub rule_overrides: HashMap<&'static str, RuleSetting>,
    /// Where the config was loaded from, if anywhere.
    pub source: Option<String>,
    pub distro: Option<String>,
    pub online: bool,
    pub searxng_url: Option<String>,
    pub plugins: Vec<PluginSpec>,
    pub custom_rules: Vec<CustomRule>,
}

/// Topics that are commonly provided by infrastructure outside any workspace.
pub const DEFAULT_EXTERNAL_TOPICS: &[&str] = &[
    "/tf",
    "/tf_static",
    "/clock",
    "/rosout",
    "/parameter_events",
    "/diagnostics",
    "/joy",
    "/cmd_vel",
    "/initialpose",
    "/goal_pose",
    "/clicked_point",
];

const DEFAULT_TEST_PATHS: &[&str] = &[
    "**/test/**",
    "**/tests/**",
    "**/test_*.cpp",
    "**/test_*.py",
    "**/*_test.cpp",
    "**/*_test.py",
];

impl Default for Config {
    fn default() -> Self {
        Config::from_raw(RawConfig::default(), None).expect("default config is valid")
    }
}

fn build_globs(patterns: &[String]) -> Result<GlobSet, String> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        let g = Glob::new(p).map_err(|e| format!("invalid glob `{p}`: {e}"))?;
        b.add(g);
    }
    b.build().map_err(|e| e.to_string())
}

impl Config {
    pub fn from_raw(raw: RawConfig, source: Option<String>) -> Result<Self, String> {
        let tests: Vec<String> = raw
            .test_paths
            .clone()
            .unwrap_or_else(|| DEFAULT_TEST_PATHS.iter().map(|s| s.to_string()).collect());
        let mut overrides = HashMap::new();
        for (k, v) in &raw.rules {
            let rule = rules::find(k).ok_or_else(|| format!("unknown rule `{k}` in [rules]"))?;
            let setting = match v.to_ascii_lowercase().as_str() {
                "off" | "false" | "disable" | "disabled" => RuleSetting::Off,
                "on" | "true" | "enable" | "enabled" => RuleSetting::On(rule.severity),
                other => RuleSetting::On(
                    Severity::parse(other)
                        .ok_or_else(|| format!("invalid setting `{v}` for rule {k}"))?,
                ),
            };
            overrides.insert(rule.id, setting);
        }
        let fail_on = match &raw.fail_on {
            Some(s) => Severity::parse(s).ok_or_else(|| format!("invalid fail_on `{s}`"))?,
            None => Severity::Warning,
        };
        let mut external: Vec<String> = DEFAULT_EXTERNAL_TOPICS
            .iter()
            .map(|s| s.to_string())
            .collect();
        external.extend(raw.external_topics.iter().cloned());
        Ok(Config {
            ignore: build_globs(&raw.ignore)?,
            test_paths: build_globs(&tests)?,
            external_topics: external,
            fail_on,
            rule_overrides: overrides,
            source,
            distro: raw.distro.clone(),
            online: raw.online,
            searxng_url: raw.searxng_url.clone(),
            plugins: plugin_specs(&raw.plugins)?,
            custom_rules: custom_rules(&raw.custom_rules)?,
        })
    }

    /// Loads `rosfix.toml` from `dir` (or the legacy `ros2-safety.toml`).
    /// A malformed config is an error, never silently replaced by defaults.
    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        for name in ["rosfix.toml", "ros2-safety.toml"] {
            let p = dir.join(name);
            if p.is_file() {
                let merged = extends::load(&p)?;
                let raw: RawConfig = merged
                    .try_into()
                    .map_err(|e| format!("{}: {e}", p.display()))?;
                return Config::from_raw(raw, Some(p.display().to_string()));
            }
        }
        Ok(Config::default())
    }

    /// Effective setting for a rule, after config overrides.
    pub fn rule_setting(&self, id: &str) -> RuleSetting {
        let rule = rules::find(id).expect("known rule");
        if let Some(s) = self.rule_overrides.get(rule.id) {
            return *s;
        }
        if rule.enabled_by_default {
            RuleSetting::On(rule.severity)
        } else {
            RuleSetting::Off
        }
    }

    pub fn is_test_path(&self, rel: &str) -> bool {
        self.test_paths.is_match(rel)
    }

    pub fn is_external_topic(&self, name: &str) -> bool {
        self.external_topics.iter().any(|t| t == name)
    }
}

/// `extends`: a rosfix.toml that builds on shared ones.
///
/// `extends = ["../shared/rosfix.toml", "github:org/rosfix-config@v1/rosfix.toml"]` lists
/// bases, applied in order before the file itself. Local paths are read directly (relative
/// to the file that names them). Remote bases (`https://` or `github:`) are read from the
/// cache that `rosfix config fetch` fills: analysis never downloads anything.
///
/// Merging: tables merge key by key, later values win; `plugins`, `custom_rules`, `ignore`
/// and `external_topics` are concatenated instead. Plugin paths in a local base are made
/// absolute, so they keep pointing at the base's files. A remote base may not list plugins
/// (there are no files next to it); add those with `rosfix plugin add`.
pub mod extends {
    use std::path::{Path, PathBuf};

    /// Arrays that accumulate across layers instead of being replaced.
    const CONCAT: [&str; 4] = ["plugins", "custom_rules", "ignore", "external_topics"];
    /// Bases of bases are followed this deep.
    const MAX_DEPTH: usize = 8;

    /// The configuration at `path` with its bases applied.
    pub fn load(path: &Path) -> Result<toml::Table, String> {
        let mut stack = Vec::new();
        layer(Layer::Local(path.to_path_buf()), &mut stack)
    }

    enum Layer {
        Local(PathBuf),
        Remote(String),
    }

    /// The download URL of a remote `extends` entry, or `None` for a local path.
    pub fn remote_url(spec: &str) -> Result<Option<String>, String> {
        if let Some(rest) = spec.strip_prefix("github:") {
            let bad = || format!("`{spec}`: expected github:OWNER/REPO@REF/PATH");
            let (repo, rest) = rest.split_once('@').ok_or_else(bad)?;
            let (r#ref, file) = rest.split_once('/').ok_or_else(bad)?;
            let (owner, name) = repo.split_once('/').ok_or_else(bad)?;
            if [owner, name, r#ref, file]
                .iter()
                .any(|p| p.is_empty() || p.contains(".."))
            {
                return Err(bad());
            }
            return Ok(Some(format!(
                "https://raw.githubusercontent.com/{owner}/{name}/{}/{file}",
                r#ref
            )));
        }
        if spec.starts_with("https://") {
            return Ok(Some(spec.to_string()));
        }
        if spec.starts_with("http://") {
            return Err(format!(
                "`{spec}`: shared configurations are only fetched over https"
            ));
        }
        Ok(None)
    }

    /// Where `rosfix config fetch` keeps a remote base.
    pub fn cache_path(url: &str) -> Option<PathBuf> {
        let name: String = url
            .trim_start_matches("https://")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        crate::pack::cache_root().map(|r| r.join("config").join(format!("{name}.toml")))
    }

    fn layer(at: Layer, stack: &mut Vec<String>) -> Result<toml::Table, String> {
        let (label, text, dir) = match &at {
            Layer::Local(p) => {
                let text =
                    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let abs = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
                let dir = abs.parent().map(Path::to_path_buf);
                // The label identifies the file for loop detection: canonical, so `a/../b`
                // and symlinks name one file on every platform (`path::absolute` keeps
                // `..` on Unix).
                let id = p.canonicalize().unwrap_or(abs);
                (id.display().to_string(), text, dir)
            }
            Layer::Remote(url) => {
                let cached = cache_path(url)
                    .filter(|c| c.is_file())
                    .ok_or_else(|| {
                        format!("the shared configuration {url} is not downloaded yet; run `rosfix config fetch`")
                    })?;
                let text = std::fs::read_to_string(&cached)
                    .map_err(|e| format!("{}: {e}", cached.display()))?;
                (url.clone(), text, None)
            }
        };
        if stack.contains(&label) {
            return Err(format!("`extends` loops back to {label}"));
        }
        if stack.len() >= MAX_DEPTH {
            return Err(format!(
                "`extends` is nested more than {MAX_DEPTH} deep at {label}"
            ));
        }
        let mut table: toml::Table = toml::from_str(&text).map_err(|e| format!("{label}: {e}"))?;
        let bases = match table.remove("extends") {
            None => Vec::new(),
            Some(toml::Value::String(s)) => vec![s],
            Some(toml::Value::Array(a)) => a
                .into_iter()
                .map(|v| match v {
                    toml::Value::String(s) => Ok(s),
                    _ => Err(format!("{label}: `extends` entries must be strings")),
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(format!("{label}: `extends` must be a string or a list")),
        };
        match &dir {
            Some(d) if !stack.is_empty() => absolutize_plugins(&mut table, d),
            None if table.contains_key("plugins") => {
                return Err(format!(
                    "{label}: a shared configuration fetched from the web cannot list [[plugins]]; \
                     add them with `rosfix plugin add`"
                ));
            }
            _ => {}
        }
        stack.push(label.clone());
        let mut merged = toml::Table::new();
        for b in bases {
            let next = match remote_url(&b)? {
                Some(url) => Layer::Remote(url),
                None => match &dir {
                    Some(d) => Layer::Local(d.join(&b)),
                    None => {
                        return Err(format!(
                            "{label}: a shared configuration from the web can only extend other web ones, not `{b}`"
                        ));
                    }
                },
            };
            let base = layer(next, stack).map_err(|e| format!("{e}\n  (extended by {label})"))?;
            merge(&mut merged, base);
        }
        stack.pop();
        merge(&mut merged, table);
        Ok(merged)
    }

    /// Makes `path` and `runtime` of a base's plugins absolute (they are relative to it).
    fn absolutize_plugins(table: &mut toml::Table, dir: &Path) {
        let Some(toml::Value::Array(plugins)) = table.get_mut("plugins") else {
            return;
        };
        for p in plugins.iter_mut().filter_map(toml::Value::as_table_mut) {
            for key in ["path", "runtime"] {
                if let Some(toml::Value::String(rel)) = p.get(key) {
                    let abs = dir.join(rel).display().to_string();
                    p.insert(key.into(), toml::Value::String(abs));
                }
            }
        }
    }

    /// Applies `top` over `base`.
    pub(crate) fn merge(base: &mut toml::Table, top: toml::Table) {
        for (k, v) in top {
            match (base.get_mut(&k), v) {
                (Some(toml::Value::Table(b)), toml::Value::Table(t)) => merge(b, t),
                (Some(toml::Value::Array(b)), toml::Value::Array(t))
                    if CONCAT.contains(&k.as_str()) =>
                {
                    b.extend(t)
                }
                (_, v) => {
                    base.insert(k, v);
                }
            }
        }
    }

    /// Every remote base named by the configuration at `path` (and by its local bases).
    pub fn remote_bases(path: &Path) -> Result<Vec<String>, String> {
        let mut out = Vec::new();
        collect(path, &mut out, 0)?;
        Ok(out)
    }

    fn collect(path: &Path, out: &mut Vec<String>, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Ok(());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let table: toml::Table =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let list: Vec<String> = match table.get("extends") {
            Some(toml::Value::String(s)) => vec![s.clone()],
            Some(toml::Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => Vec::new(),
        };
        for b in list {
            match remote_url(&b)? {
                Some(url) => {
                    if !out.contains(&url) {
                        out.push(url);
                    }
                }
                None => {
                    let dir = path.parent().unwrap_or(Path::new("."));
                    collect(&dir.join(&b), out, depth + 1)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rules_and_rejects_unknown() {
        let raw: RawConfig = toml::from_str("[rules]\nP003 = \"off\"\nQ001 = \"warning\"").unwrap();
        let c = Config::from_raw(raw, None).unwrap();
        assert_eq!(c.rule_setting("P003"), RuleSetting::Off);
        assert_eq!(c.rule_setting("Q001"), RuleSetting::On(Severity::Warning));
        let bad: RawConfig = toml::from_str("[rules]\nZZZ = \"off\"").unwrap();
        assert!(Config::from_raw(bad, None).is_err());
    }

    #[test]
    fn unknown_top_level_key_is_error() {
        assert!(toml::from_str::<RawConfig>("ignore_pathz = []").is_err());
    }

    fn plugins(toml_text: &str) -> Result<Config, String> {
        let raw: RawConfig = toml::from_str(toml_text).map_err(|e| e.to_string())?;
        Config::from_raw(raw, None)
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn plugin_entries_are_validated() {
        let c = plugins(
            "[[plugins]]\npath = \"tools/no_ip.wasm\"\nkinds = [\"launch_py\"]\ntimeout_ms = 500\n",
        )
        .unwrap();
        assert_eq!(c.plugins[0].name, "no_ip");
        assert_eq!(c.plugins[0].kinds, vec![FileKind::LaunchPy]);
        assert_eq!(c.plugins[0].timeout_ms, Some(500));

        for bad in [
            "[[plugins]]\npath = \"\"\n",
            "[[plugins]]\npath = \"a.wasm\"\nkinds = [\"launch\"]\n",
            "[[plugins]]\npath = \"a.wasm\"\nfuel = 0\n",
            "[[plugins]]\npath = \"a.wasm\"\ntimeout_ms = 0\n",
            "[[plugins]]\npath = \"a.wasm\"\nmemory_mb = 100000\n",
            "[[plugins]]\npath = \"a.wasm\"\nname = \"bad name\"\n",
            "[[plugins]]\npath = \"a.wasm\"\n[[plugins]]\npath = \"x/a.wasm\"\n",
            "[[plugins]]\npath = \"a.wasm\"\nunknown = 1\n",
            "[[plugins]]\npath = \"a.wasm\"\ninclude = [\"graph\"]\n",
            "[[plugins]]\npath = \"a.wasm\"\nrules = { a = \"loud\" }\n",
            "[[plugins]]\npath = \"a.wasm\"\nrules = { \"bad id\" = \"off\" }\n",
        ] {
            assert!(plugins(bad).is_err(), "accepted: {bad}");
        }
    }

    #[cfg(not(feature = "plugins"))]
    #[test]
    fn plugins_need_the_feature() {
        let err = plugins("[[plugins]]\npath = \"a.wasm\"\n").unwrap_err();
        assert!(err.contains("--features plugins"), "{err}");
    }

    #[test]
    fn file_kind_names_round_trip() {
        for k in crate::agents::ALL_INPUTS {
            assert_eq!(FileKind::parse(k.as_str()), Some(*k));
        }
    }

    #[test]
    fn test_path_globs() {
        let c = Config::default();
        assert!(c.is_test_path("pkg/test/test_x.cpp"));
        assert!(!c.is_test_path("pkg/src/x.cpp"));
    }

    #[test]
    fn extends_merges_shared_configurations() {
        let d = tempfile::tempdir().unwrap();
        let shared = d.path().join("shared");
        let ws = d.path().join("ws");
        std::fs::create_dir_all(shared.join("tools")).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            shared.join("rosfix.toml"),
            "ignore = [\"vendor/**\"]\nfail_on = \"error\"\n[rules]\nP003 = \"off\"\nQ001 = \"info\"\n\
             [[custom_rules]]\nid = \"team\"\nnode_requires_param = \"use_sim_time\"\n\
             [[plugins]]\npath = \"tools/team.wasm\"\n",
        )
        .unwrap();
        std::fs::write(
            ws.join("rosfix.toml"),
            "extends = \"../shared/rosfix.toml\"\nignore = [\"build/**\"]\n[rules]\nQ001 = \"error\"\n\
             [[custom_rules]]\nid = \"mine\"\npattern = \"TODO\"\n",
        )
        .unwrap();
        let t = extends::load(&ws.join("rosfix.toml")).unwrap();
        assert_eq!(t["fail_on"].as_str(), Some("error"));
        assert_eq!(t["ignore"].as_array().unwrap().len(), 2);
        assert_eq!(t["rules"]["P003"].as_str(), Some("off"));
        assert_eq!(
            t["rules"]["Q001"].as_str(),
            Some("error"),
            "the workspace wins"
        );
        let ids: Vec<_> = t["custom_rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["team", "mine"]);
        let plugin = t["plugins"][0]["path"].as_str().unwrap();
        assert!(Path::new(plugin).is_absolute(), "{plugin}");
        assert!(
            plugin
                .replace('\\', "/")
                .ends_with("shared/tools/team.wasm"),
            "{plugin}"
        );
        // The shared configuration lists a plugin, which only a `plugins` build accepts.
        #[cfg(feature = "plugins")]
        assert_eq!(Config::load_from_dir(&ws).unwrap().custom_rules.len(), 2);
        #[cfg(not(feature = "plugins"))]
        assert!(
            Config::load_from_dir(&ws)
                .unwrap_err()
                .contains("without the `plugins` feature")
        );

        // Loops and missing remote bases are errors that say what to do.
        std::fs::write(
            shared.join("rosfix.toml"),
            "extends = \"../ws/rosfix.toml\"\n",
        )
        .unwrap();
        assert!(
            extends::load(&ws.join("rosfix.toml"))
                .unwrap_err()
                .contains("loops")
        );
        std::fs::write(
            ws.join("rosfix.toml"),
            "extends = \"github:o/never-fetched@v1/rosfix.toml\"\n",
        )
        .unwrap();
        assert!(
            extends::load(&ws.join("rosfix.toml"))
                .unwrap_err()
                .contains("rosfix config fetch")
        );
        assert_eq!(
            extends::remote_bases(&ws.join("rosfix.toml")).unwrap(),
            ["https://raw.githubusercontent.com/o/never-fetched/v1/rosfix.toml"]
        );
    }
}
