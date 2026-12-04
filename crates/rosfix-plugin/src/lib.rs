//! Write [rosfix](https://crates.io/crates/rosfix) rules as WebAssembly plugins.
//!
//! A plugin is a `wasm32-wasip1` program. rosfix sends it the workspace files and the
//! resolved launch graph, and it returns findings. This crate gives you typed access
//! to both and handles stdin, stdout and the protocol check:
//!
//! ```no_run
//! use rosfix_plugin::{run, Finding, Input};
//!
//! fn main() -> std::process::ExitCode {
//!     run(|input: &Input| {
//!         input
//!             .graph
//!             .nodes()
//!             .filter(|n| n.name.is_none())
//!             .map(|n| Finding::on(&n.declared_at, "node-unnamed", "give every node an explicit name"))
//!             .collect()
//!     })
//! }
//! ```
//!
//! - Input types: [`Input`], [`File`], [`Graph`], [`LaunchFile`], [`Node`], [`Endpoint`],
//!   and on request [`ParamFile`]s and [`Manifest`]s. String-valued fields are enums
//!   ([`FileKind`], [`NodeKind`], [`EndpointKind`], …).
//! - Settings from rosfix.toml: [`Input::options`].
//! - Locations: [`File::find`], [`File::tokens`], [`File::at_byte`], [`File::span`],
//!   [`Finding::on`].
//! - Cross-node queries: [`LaunchFile::topics`], [`LaunchFile::services`],
//!   [`LaunchFile::actions`], [`LaunchFile::node`], [`Graph::nodes`].
//! - Output: [`Finding`] with [`Finding::related`] and [`Finding::fix`]; rule metadata
//!   with [`Plugin::rule`]; debug lines with [`debug!`].
//! - Tests without Wasm: the [`testing`] module.
//!
//! # Compatibility
//!
//! `protocol` is a major version: rosfix raises it only for a change that would break
//! existing plugins, and this crate rejects input of any other version. New data is
//! added as optional fields under the same version; unknown fields and enum values are
//! tolerated, so a plugin built today keeps working with a newer rosfix. [`Input::rosfix`]
//! names the rosfix version, for plugins that want to use a newer field when present.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod finding;
mod graph;
mod kinds;
mod log;
pub mod testing;
mod text;

pub use finding::{Edit, Finding, Fix, Related, RuleInfo, Severity};
pub use graph::{Exchange, NodeEndpoint, Topic};
pub use kinds::{
    BuildType, DepKind, Durability, EndpointKind, FileKind, Implementation, NodeKind, Reliability,
};
pub use log::log;
/// The `serde_json` version [`Param::value`] and [`Input::options`] use, so plugins need
/// not depend on it.
pub use serde_json;
pub use text::Token;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::process::ExitCode;

/// The protocol version this crate implements.
pub const PROTOCOL: u32 = 1;

/// Everything rosfix sends to a plugin.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Input {
    /// Protocol version; [`run`] rejects versions it does not know.
    pub protocol: u32,
    /// The plugin's name from rosfix.toml.
    pub plugin: String,
    /// The rosfix version that sent the input (absent before rosfix sent it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rosfix: Option<String>,
    /// `options` from the plugin's entry in rosfix.toml (see [`Input::options`]).
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub options: serde_json::Value,
    /// Workspace files (filtered by `kinds` in rosfix.toml).
    pub files: Vec<File>,
    /// The resolved launch graph (empty when the workspace has no launch files).
    #[serde(default)]
    pub graph: Graph,
    /// Parsed parameter files, when the entry sets `include = ["params"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamFile>,
    /// Parsed package manifests, when the entry sets `include = ["manifests"]`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manifests: Vec<Manifest>,
}

impl Input {
    /// Files of one kind.
    pub fn files_of_kind<'a>(&'a self, kind: &'a FileKind) -> impl Iterator<Item = &'a File> + 'a {
        self.files.iter().filter(move |f| &f.kind == kind)
    }

    /// The file at `path`, if it was sent.
    pub fn file(&self, path: &str) -> Option<&File> {
        self.files.iter().find(|f| f.path == path)
    }

    /// The plugin's `options` table from rosfix.toml, deserialised into your type.
    /// Missing options deserialise from an empty table, so give fields `#[serde(default)]`.
    ///
    /// ```
    /// # use rosfix_plugin::testing::InputBuilder;
    /// #[derive(serde::Deserialize, Default)]
    /// #[serde(default)]
    /// struct Opts { allowed: Vec<String> }
    ///
    /// let input = InputBuilder::new().option("allowed", vec!["10.0.0.0/8"]).build();
    /// let opts: Opts = input.options().unwrap();
    /// assert_eq!(opts.allowed, ["10.0.0.0/8"]);
    /// ```
    pub fn options<T: DeserializeOwned>(&self) -> Result<T, String> {
        let value = if self.options.is_null() {
            serde_json::Value::Object(Default::default())
        } else {
            self.options.clone()
        };
        serde_json::from_value(value).map_err(|e| format!("invalid `options` in rosfix.toml: {e}"))
    }
}

/// One workspace file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct File {
    /// Path relative to the workspace root, `/`-separated.
    pub path: String,
    /// What the file is.
    pub kind: FileKind,
    /// Full text.
    pub text: String,
}

/// The launch graph: every launch file and the nodes it starts, as rosfix resolved them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Graph {
    /// One entry per launch file analysed as a root.
    #[serde(default)]
    pub launch_files: Vec<LaunchFile>,
}

/// A launch file and the nodes it starts (including through includes).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchFile {
    /// Path of the launch file.
    pub root: String,
    /// Some launch content could not be interpreted; `nodes` may be incomplete.
    #[serde(default)]
    pub partial: bool,
    /// The nodes it starts.
    #[serde(default)]
    pub nodes: Vec<Node>,
}

/// A location in a workspace file (1-based line and column, column in characters).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct At {
    /// File path.
    pub path: String,
    /// 1-based line.
    pub line: usize,
    /// 1-based column, in characters.
    pub column: usize,
}

/// A node started by a launch file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Node {
    /// How the launch file starts it.
    pub kind: NodeKind,
    /// ROS package, when known.
    pub package: Option<String>,
    /// Executable (or component plugin), when known.
    pub executable: Option<String>,
    /// Node name, when set or known.
    pub name: Option<String>,
    /// Resolved namespace (`/` when none).
    pub namespace: String,
    /// Fully qualified name, such as `/robot/driver`, when known.
    pub fq_name: Option<String>,
    /// Where the node is declared.
    pub declared_at: At,
    /// Whether rosfix found the node's source.
    pub implementation: Implementation,
    /// Parameters bound by the launch file and parameter files, in load order.
    #[serde(default)]
    pub parameters: Vec<Param>,
    /// Remaps, fully resolved against the node's namespace.
    #[serde(default)]
    pub remaps: Vec<Remap>,
    /// Topics, services and actions of the node's source, after remapping.
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
    /// False when some endpoints may be missing.
    #[serde(default)]
    pub endpoints_complete: bool,
}

impl Node {
    /// The effective value of a parameter (the last source wins).
    pub fn param(&self, name: &str) -> Option<&Param> {
        self.parameters.iter().rev().find(|p| p.name == name)
    }
}

/// A parameter value.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Param {
    /// Parameter name (dotted for nested keys).
    pub name: String,
    /// The value, or null when it is not a literal (a substitution, for example).
    pub value: serde_json::Value,
    /// The value as written, when it is not a literal.
    pub raw: Option<String>,
    /// Where the value is written.
    pub at: At,
}

/// A topic remap.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Remap {
    /// Resolved original name.
    pub from: String,
    /// Resolved new name.
    pub to: String,
}

/// A topic, service or action endpoint of a node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Endpoint {
    /// Its role.
    pub kind: EndpointKind,
    /// Resolved name.
    pub name: String,
    /// Message type, such as `sensor_msgs/msg/LaserScan`, when known.
    #[serde(rename = "type")]
    pub msg_type: Option<String>,
    /// QoS, as far as it is known statically.
    #[serde(default)]
    pub qos: Qos,
    /// Where the endpoint is created in source code.
    pub at: At,
}

/// Statically known QoS policies (`None` = not known).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Qos {
    /// Reliability.
    pub reliability: Option<Reliability>,
    /// Durability.
    pub durability: Option<Durability>,
    /// History depth.
    pub depth: Option<u32>,
    /// KEEP_ALL history.
    #[serde(default)]
    pub keep_all: bool,
}

/// A parameter file as rosfix parsed it (`include = ["params"]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamFile {
    /// File path.
    pub path: String,
    /// One section per node key.
    #[serde(default)]
    pub sections: Vec<ParamSection>,
}

/// The parameters of one node key in a parameter file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamSection {
    /// The node key as written: `controller_server`, `/**`, `ns/node`.
    pub node: String,
    /// Where the key is written.
    pub at: At,
    /// Flattened (dotted) parameters, located at their values.
    #[serde(default)]
    pub params: Vec<Param>,
}

/// A package manifest as rosfix parsed it (`include = ["manifests"]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    /// Path of package.xml.
    pub path: String,
    /// Package name.
    pub name: String,
    /// Workspace-relative package directory (`""` for the root).
    #[serde(default)]
    pub dir: String,
    /// Build type.
    pub build_type: BuildType,
    /// Declared dependencies.
    #[serde(default)]
    pub depends: Vec<Dependency>,
}

/// A dependency declared in package.xml.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dependency {
    /// Package depended on.
    pub name: String,
    /// The tag it is declared with.
    pub kind: DepKind,
    /// Where it is declared.
    pub at: At,
}

impl Manifest {
    /// Whether the package declares a dependency on `name` with any tag.
    pub fn depends_on(&self, name: &str) -> bool {
        self.depends.iter().any(|d| d.name == name)
    }
}

/// What a plugin prints.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    /// Findings, without duplicates.
    pub findings: Vec<Finding>,
    /// Declared rule metadata.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<RuleInfo>,
    /// Debug lines written with [`debug!`] or [`log()`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log: Vec<String>,
}

/// A plugin with declared rules. [`run`] is `Plugin::new().run(rule)`.
///
/// ```no_run
/// use rosfix_plugin::{Plugin, RuleInfo, Severity};
///
/// fn main() -> std::process::ExitCode {
///     Plugin::new()
///         .rule(RuleInfo::new("node-unnamed", "Every node has an explicit name").severity(Severity::Error))
///         .run(|input| Vec::new())
/// }
/// ```
#[derive(Debug, Clone, Default)]
pub struct Plugin {
    rules: Vec<RuleInfo>,
}

impl Plugin {
    /// A plugin with no declared rules.
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares one of the plugin's rules.
    pub fn rule(mut self, r: RuleInfo) -> Self {
        self.rules.push(r);
        self
    }

    /// Parses and version-checks `json`, applies `rule`, and returns the output: findings
    /// without duplicates, the declared rules, and the debug lines written meanwhile.
    pub fn evaluate(
        &self,
        json: &str,
        rule: impl FnOnce(&Input) -> Vec<Finding>,
    ) -> Result<Output, String> {
        let input: Input = serde_json::from_str(json)
            .map_err(|e| format!("input is not rosfix plugin JSON: {e}"))?;
        if input.protocol != PROTOCOL {
            return Err(format!(
                "rosfix sent protocol {}, this plugin supports {PROTOCOL}; rebuild it with a matching rosfix-plugin",
                input.protocol
            ));
        }
        log::reset();
        let findings = dedup(rule(&input));
        Ok(Output {
            findings,
            rules: self.rules.clone(),
            log: log::take(),
        })
    }

    /// [`evaluate`](Self::evaluate), encoded as the JSON rosfix reads.
    pub fn check(
        &self,
        json: &str,
        rule: impl FnOnce(&Input) -> Vec<Finding>,
    ) -> Result<String, String> {
        let out = self.evaluate(json, rule)?;
        serde_json::to_string(&out).map_err(|e| e.to_string())
    }

    /// Reads the input from stdin, runs `rule`, and writes the output to stdout. Return
    /// its result from `main`: on any error, including a panic, it prints the cause to
    /// stderr and exits with code 2, which rosfix reports as W002.
    pub fn run(&self, rule: impl FnOnce(&Input) -> Vec<Finding>) -> ExitCode {
        // wasm32-wasip1 aborts on panic; print a readable cause first.
        std::panic::set_hook(Box::new(|info| {
            let at = info.location().map(|l| (l.file(), l.line()));
            eprintln!("{}", describe_panic(info.payload(), at));
        }));
        let mut raw = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut raw) {
            eprintln!("cannot read input: {e}");
            return ExitCode::from(2);
        }
        match self.check(&raw, rule) {
            Ok(out) => {
                let mut stdout = std::io::stdout().lock();
                if stdout
                    .write_all(out.as_bytes())
                    .and_then(|()| stdout.flush())
                    .is_err()
                {
                    return ExitCode::from(2);
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(2)
            }
        }
    }
}

/// Keeps the first finding for each (path, line, column, rule): a launch file included
/// by two analysed launch files otherwise yields the same finding twice.
fn dedup(findings: Vec<Finding>) -> Vec<Finding> {
    let mut seen = HashSet::new();
    let keys: Vec<bool> = findings
        .iter()
        .map(|f| {
            let (p, l, c, r) = f.key();
            seen.insert((p.to_owned(), l, c, r.to_owned()))
        })
        .collect();
    findings
        .into_iter()
        .zip(keys)
        .filter_map(|(f, keep)| keep.then_some(f))
        .collect()
}

/// The one-line message printed when a plugin panics.
fn describe_panic(payload: &(dyn std::any::Any + Send), at: Option<(&str, u32)>) -> String {
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown cause");
    match at {
        Some((file, line)) => format!("plugin panicked at {file}:{line}: {message}"),
        None => format!("plugin panicked: {message}"),
    }
}

/// Parses `json` as plugin input and applies `rule`, returning the output JSON.
/// To test a rule, [`testing::InputBuilder::check`] is usually simpler.
pub fn check(json: &str, rule: impl FnOnce(&Input) -> Vec<Finding>) -> Result<String, String> {
    Plugin::new().check(json, rule)
}

/// Reads the input from stdin, runs `rule`, and writes the findings to stdout
/// (`Plugin::new().run(rule)`). Return its result from `main`.
pub fn run(rule: impl FnOnce(&Input) -> Vec<Finding>) -> ExitCode {
    Plugin::new().run(rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Input exactly as rosfix writes it, including a field this SDK does not know.
    const INPUT: &str = r#"{"protocol":1,"plugin":"t","rosfix":"0.9.0","options":{"strict":true},
      "files":[{"path":"a.yaml","kind":"param_yaml","text":"x: 1"}],
      "graph":{"launch_files":[{"root":"l.py","partial":false,"nodes":[{"kind":"node","package":"p","executable":"e",
      "name":null,"namespace":"/","fq_name":null,"declared_at":{"path":"l.py","line":3,"column":9},
      "implementation":"external","parameters":[{"name":"rate","value":5,"raw":null,"at":{"path":"l.py","line":3,"column":40}}],
      "remaps":[],"endpoints":[{"kind":"publisher","name":"/scan","type":null,
      "qos":{"reliability":"best_effort","durability":null,"depth":5,"keep_all":false},"at":{"path":"n.cpp","line":7,"column":3}}],
      "endpoints_complete":false,"added_later":true}]}]},
      "params":[{"path":"a.yaml","sections":[{"node":"drv","at":{"path":"a.yaml","line":1,"column":1},
        "params":[{"name":"rate","value":5,"raw":"5","at":{"path":"a.yaml","line":3,"column":11}}]}]}],
      "manifests":[{"path":"p/package.xml","name":"p","dir":"p","build_type":"ament_cmake",
        "depends":[{"name":"rclcpp","kind":"depend","at":{"path":"p/package.xml","line":5,"column":3}}]}]}"#;

    #[test]
    fn parses_input_and_writes_findings() {
        let out = check(INPUT, |i| {
            assert_eq!(i.rosfix.as_deref(), Some("0.9.0"));
            assert_eq!(i.files_of_kind(&FileKind::ParamYaml).count(), 1);
            assert!(i.file("a.yaml").is_some());
            let n = &i.graph.launch_files[0].nodes[0];
            assert_eq!(n.kind, NodeKind::Node);
            assert_eq!(n.implementation, Implementation::External);
            assert_eq!(n.endpoints[0].kind, EndpointKind::Publisher);
            assert_eq!(
                n.endpoints[0].qos.reliability,
                Some(Reliability::BestEffort)
            );
            assert_eq!(
                n.param("rate").map(|p| p.value.clone()),
                Some(serde_json::json!(5))
            );
            assert_eq!(i.params[0].sections[0].params[0].raw.as_deref(), Some("5"));
            assert_eq!(i.manifests[0].build_type, BuildType::AmentCmake);
            assert!(i.manifests[0].depends_on("rclcpp"));
            assert_eq!(i.manifests[0].depends[0].kind, DepKind::Depend);
            vec![Finding::on(&n.declared_at, "r", "m")
                .severity(Severity::Error)
                .help("h")]
        })
        .unwrap();
        assert_eq!(
            out,
            r#"{"findings":[{"path":"l.py","line":3,"column":9,"rule":"r","message":"m","severity":"error","help":"h"}]}"#
        );
    }

    #[test]
    fn options_deserialise_into_a_plugin_type() {
        #[derive(Debug, Deserialize, Default)]
        #[serde(default)]
        struct Opts {
            strict: bool,
            allowed: Vec<String>,
        }
        let input: Input = serde_json::from_str(INPUT).unwrap();
        let o: Opts = input.options().unwrap();
        assert!(o.strict && o.allowed.is_empty());
        let none: Input =
            serde_json::from_str(r#"{"protocol":1,"plugin":"t","files":[]}"#).unwrap();
        assert!(!none.options::<Opts>().unwrap().strict);
        let mut bad = none.clone();
        bad.options = serde_json::json!({"strict": "yes"});
        assert!(bad
            .options::<Opts>()
            .unwrap_err()
            .contains("invalid `options`"));
    }

    #[test]
    fn older_input_without_graph_is_accepted() {
        let out = check(r#"{"protocol":1,"plugin":"t","files":[]}"#, |i| {
            assert!(i.graph.launch_files.is_empty() && i.params.is_empty());
            Vec::new()
        })
        .unwrap();
        assert_eq!(out, r#"{"findings":[]}"#);
    }

    #[test]
    fn unknown_protocol_is_an_error() {
        let err = check(r#"{"protocol":2,"plugin":"t","files":[]}"#, |_| Vec::new()).unwrap_err();
        assert!(err.contains("protocol 2"), "{err}");
    }

    #[test]
    fn duplicates_are_dropped_and_rules_and_log_are_written() {
        let plugin = Plugin::new().rule(RuleInfo::new("r", "a rule"));
        let out = plugin
            .check(r#"{"protocol":1,"plugin":"t","files":[]}"#, |_| {
                crate::debug!("checked {} files", 0);
                vec![
                    Finding::new("a", "r", "first").at(1, 1),
                    Finding::new("a", "r", "same place").at(1, 1),
                    Finding::new("a", "r", "elsewhere").at(2, 1),
                ]
            })
            .unwrap();
        assert_eq!(
            out,
            r#"{"findings":[{"path":"a","line":1,"column":1,"rule":"r","message":"first"},{"path":"a","line":2,"column":1,"rule":"r","message":"elsewhere"}],"rules":[{"id":"r","summary":"a rule"}],"log":["checked 0 files"]}"#
        );
    }

    #[test]
    fn log_is_capped_and_reset_per_run() {
        let plugin = Plugin::new();
        let input = r#"{"protocol":1,"plugin":"t","files":[]}"#;
        let out = plugin
            .evaluate(input, |_| {
                for i in 0..150 {
                    log(format!("line {i}\nsecond"));
                }
                log("x".repeat(600));
                Vec::new()
            })
            .unwrap();
        assert_eq!(out.log.len(), log::MAX_LINES);
        let again = plugin.evaluate(input, |_| Vec::new()).unwrap();
        assert!(again.log.is_empty());
        let long = plugin
            .evaluate(input, |_| {
                log("y".repeat(600));
                Vec::new()
            })
            .unwrap();
        assert_eq!(long.log[0].chars().count(), log::MAX_CHARS);
    }

    #[test]
    fn panics_are_described_in_one_line() {
        let msg: Box<dyn std::any::Any + Send> = Box::new("index out of bounds");
        assert_eq!(
            describe_panic(msg.as_ref(), Some(("src/main.rs", 42))),
            "plugin panicked at src/main.rs:42: index out of bounds"
        );
        let owned: Box<dyn std::any::Any + Send> = Box::new(String::from("boom"));
        assert_eq!(
            describe_panic(owned.as_ref(), None),
            "plugin panicked: boom"
        );
        let other: Box<dyn std::any::Any + Send> = Box::new(7_u8);
        assert_eq!(
            describe_panic(other.as_ref(), None),
            "plugin panicked: unknown cause"
        );
    }
}
