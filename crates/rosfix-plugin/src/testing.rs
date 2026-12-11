//! Unit-test rules on the host, without writing input JSON or building Wasm.
//!
//! ```
//! use rosfix_plugin::testing::{summary, InputBuilder, NodeSpec};
//! use rosfix_plugin::{Finding, Input};
//!
//! fn rule(input: &Input) -> Vec<Finding> {
//!     input
//!         .graph
//!         .nodes()
//!         .filter(|n| n.name.is_none())
//!         .map(|n| Finding::on(&n.declared_at, "node-unnamed", "name the node"))
//!         .collect()
//! }
//!
//! let findings = InputBuilder::new()
//!     .node(NodeSpec::new("cam", "driver"))
//!     .node(NodeSpec::new("cam", "viewer").name("viewer"))
//!     .check(rule);
//! assert_eq!(summary(&findings), ["pkg/launch/test.launch.py:1:1 node-unnamed"]);
//! ```
//!
//! [`InputBuilder::check`] serialises the input to the protocol JSON and runs the rule
//! the way [`run`](crate::run) does inside rosfix, so a test also covers parsing.

use crate::{
    At, Durability, Endpoint, EndpointKind, File, FileKind, Finding, Graph, Implementation, Input,
    LaunchFile, Manifest, Node, NodeKind, Output, Param, ParamFile, Plugin, Qos, Reliability,
    Remap, PROTOCOL,
};

/// Builds an [`Input`] with one launch file.
#[derive(Debug, Clone)]
pub struct InputBuilder {
    plugin: String,
    files: Vec<File>,
    root: String,
    partial: bool,
    nodes: Vec<NodeSpec>,
    options: serde_json::Map<String, serde_json::Value>,
    params: Vec<ParamFile>,
    manifests: Vec<Manifest>,
}

impl Default for InputBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl InputBuilder {
    /// An empty input for plugin `test`, launch file `pkg/launch/test.launch.py`.
    pub fn new() -> Self {
        InputBuilder {
            plugin: "test".into(),
            files: Vec::new(),
            root: "pkg/launch/test.launch.py".into(),
            partial: false,
            nodes: Vec::new(),
            options: serde_json::Map::new(),
            params: Vec::new(),
            manifests: Vec::new(),
        }
    }

    /// Sets one key of the plugin's `options` table, as rosfix.toml would.
    pub fn option(mut self, key: impl Into<String>, value: impl Into<serde_json::Value>) -> Self {
        self.options.insert(key.into(), value.into());
        self
    }

    /// Adds a parsed parameter file, as sent with `include = ["params"]`.
    pub fn params_file(mut self, p: ParamFile) -> Self {
        self.params.push(p);
        self
    }

    /// Adds a parsed manifest, as sent with `include = ["manifests"]`.
    pub fn manifest(mut self, m: Manifest) -> Self {
        self.manifests.push(m);
        self
    }

    /// The plugin name rosfix passes (its `name` in rosfix.toml).
    pub fn plugin(mut self, name: impl Into<String>) -> Self {
        self.plugin = name.into();
        self
    }

    /// Adds a workspace file.
    pub fn file(
        mut self,
        path: impl Into<String>,
        kind: FileKind,
        text: impl Into<String>,
    ) -> Self {
        self.files.push(File {
            path: path.into(),
            kind,
            text: text.into(),
        });
        self
    }

    /// The launch file path; nodes are declared in it unless given another location.
    pub fn launch_root(mut self, path: impl Into<String>) -> Self {
        self.root = path.into();
        self
    }

    /// Marks the launch file as only partly interpreted.
    pub fn partial(mut self) -> Self {
        self.partial = true;
        self
    }

    /// Adds a node to the launch file. Without [`NodeSpec::declared_at`], the n-th node
    /// is declared on line n, column 1, of the launch file.
    pub fn node(mut self, node: NodeSpec) -> Self {
        self.nodes.push(node);
        self
    }

    /// The input as rosfix would send it.
    pub fn to_json(&self) -> String {
        let nodes = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| n.build(At::new(&self.root, i + 1, 1)))
            .collect();
        let input = Input {
            protocol: PROTOCOL,
            plugin: self.plugin.clone(),
            rosfix: Some("test".into()),
            options: if self.options.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::Value::Object(self.options.clone())
            },
            params: self.params.clone(),
            manifests: self.manifests.clone(),
            files: self.files.clone(),
            graph: Graph {
                launch_files: if self.nodes.is_empty() && !self.partial {
                    Vec::new()
                } else {
                    vec![LaunchFile {
                        root: self.root.clone(),
                        partial: self.partial,
                        nodes,
                    }]
                },
            },
        };
        serde_json::to_string(&input).expect("input serialises")
    }

    /// The input, parsed from [`to_json`](Self::to_json).
    pub fn build(&self) -> Input {
        serde_json::from_str(&self.to_json()).expect("input parses")
    }

    /// Runs `rule` on the input through the same path as [`run`](crate::run).
    pub fn check(&self, rule: impl FnOnce(&Input) -> Vec<Finding>) -> Vec<Finding> {
        self.output(&Plugin::new(), rule).findings
    }

    /// Runs `rule` as `plugin` and returns the whole output: findings without
    /// duplicates, declared rules, and debug lines.
    pub fn output(&self, plugin: &Plugin, rule: impl FnOnce(&Input) -> Vec<Finding>) -> Output {
        plugin.evaluate(&self.to_json(), rule).expect("rule runs")
    }
}

/// A node for [`InputBuilder::node`]. Defaults: kind `node`, namespace `/`, no name,
/// implementation `resolved`, endpoints complete.
#[derive(Debug, Clone)]
pub struct NodeSpec {
    kind: NodeKind,
    package: String,
    executable: String,
    name: Option<String>,
    namespace: String,
    declared_at: Option<At>,
    implementation: Implementation,
    endpoints_complete: bool,
    params: Vec<(String, serde_json::Value)>,
    remaps: Vec<(String, String)>,
    endpoints: Vec<EndpointSpec>,
}

impl NodeSpec {
    /// A node running `executable` from `package`.
    pub fn new(package: impl Into<String>, executable: impl Into<String>) -> Self {
        NodeSpec {
            kind: NodeKind::Node,
            package: package.into(),
            executable: executable.into(),
            name: None,
            namespace: "/".into(),
            declared_at: None,
            implementation: Implementation::Resolved,
            endpoints_complete: true,
            params: Vec::new(),
            remaps: Vec::new(),
            endpoints: Vec::new(),
        }
    }

    /// How the node is started.
    pub fn kind(mut self, kind: NodeKind) -> Self {
        self.kind = kind;
        self
    }

    /// The node name; sets the fully qualified name too.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The namespace, such as `robot` or `/robot`.
    pub fn namespace(mut self, ns: impl Into<String>) -> Self {
        let ns = ns.into();
        self.namespace = format!("/{}", ns.trim_matches('/'));
        self
    }

    /// Where the node is declared.
    pub fn declared_at(mut self, at: At) -> Self {
        self.declared_at = Some(at);
        self
    }

    /// Whether rosfix found the node's source. Anything but `resolved` also marks the
    /// endpoints incomplete, as rosfix does.
    pub fn implementation(mut self, i: Implementation) -> Self {
        self.endpoints_complete = i == Implementation::Resolved;
        self.implementation = i;
        self
    }

    /// Binds a parameter (located where the node is declared).
    pub fn param(mut self, name: impl Into<String>, value: impl Into<serde_json::Value>) -> Self {
        self.params.push((name.into(), value.into()));
        self
    }

    /// Adds a resolved remap.
    pub fn remap(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.remaps.push((from.into(), to.into()));
        self
    }

    /// Adds an endpoint.
    pub fn endpoint(mut self, e: EndpointSpec) -> Self {
        self.endpoints.push(e);
        self
    }

    fn build(&self, default_at: At) -> Node {
        let declared_at = self.declared_at.clone().unwrap_or(default_at);
        let fq_name = self.name.as_ref().map(|n| {
            if self.namespace == "/" {
                format!("/{n}")
            } else {
                format!("{}/{n}", self.namespace)
            }
        });
        let source = At::new(
            format!("{}/src/{}.cpp", self.package, self.executable),
            1,
            1,
        );
        Node {
            kind: self.kind.clone(),
            package: Some(self.package.clone()),
            executable: Some(self.executable.clone()),
            name: self.name.clone(),
            namespace: self.namespace.clone(),
            fq_name,
            declared_at: declared_at.clone(),
            implementation: self.implementation.clone(),
            parameters: self
                .params
                .iter()
                .map(|(name, value)| Param {
                    name: name.clone(),
                    value: value.clone(),
                    raw: None,
                    at: declared_at.clone(),
                })
                .collect(),
            remaps: self
                .remaps
                .iter()
                .map(|(from, to)| Remap {
                    from: from.clone(),
                    to: to.clone(),
                })
                .collect(),
            endpoints: self.endpoints.iter().map(|e| e.build(&source)).collect(),
            endpoints_complete: self.endpoints_complete,
        }
    }
}

/// An endpoint for [`NodeSpec::endpoint`]. Without [`at`](Self::at), it is located at
/// `<package>/src/<executable>.cpp:1:1`.
#[derive(Debug, Clone)]
pub struct EndpointSpec {
    kind: EndpointKind,
    name: String,
    msg_type: Option<String>,
    qos: Qos,
    at: Option<At>,
}

impl EndpointSpec {
    /// An endpoint of `kind` on resolved name `name`.
    pub fn new(kind: EndpointKind, name: impl Into<String>) -> Self {
        EndpointSpec {
            kind,
            name: name.into(),
            msg_type: None,
            qos: Qos::default(),
            at: None,
        }
    }

    /// A publisher on topic `name`.
    pub fn publisher(name: impl Into<String>) -> Self {
        Self::new(EndpointKind::Publisher, name)
    }

    /// A subscription to topic `name`.
    pub fn subscription(name: impl Into<String>) -> Self {
        Self::new(EndpointKind::Subscription, name)
    }

    /// The message type, such as `sensor_msgs/msg/LaserScan`.
    pub fn msg_type(mut self, t: impl Into<String>) -> Self {
        self.msg_type = Some(t.into());
        self
    }

    /// QoS reliability.
    pub fn reliability(mut self, r: Reliability) -> Self {
        self.qos.reliability = Some(r);
        self
    }

    /// QoS durability.
    pub fn durability(mut self, d: Durability) -> Self {
        self.qos.durability = Some(d);
        self
    }

    /// QoS history depth.
    pub fn depth(mut self, depth: u32) -> Self {
        self.qos.depth = Some(depth);
        self
    }

    /// Where the endpoint is created in source.
    pub fn at(mut self, at: At) -> Self {
        self.at = Some(at);
        self
    }

    fn build(&self, default_at: &At) -> Endpoint {
        Endpoint {
            kind: self.kind.clone(),
            name: self.name.clone(),
            msg_type: self.msg_type.clone(),
            qos: self.qos.clone(),
            at: self.at.clone().unwrap_or_else(|| default_at.clone()),
        }
    }
}

/// One line per finding, `path:line:column rule` (`path rule` without a position),
/// for compact assertions.
pub fn summary(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| match (f.line(), f.column()) {
            (Some(l), Some(c)) => format!("{}:{l}:{c} {}", f.path(), f.rule()),
            (Some(l), None) => format!("{}:{l} {}", f.path(), f.rule()),
            _ => format!("{} {}", f.path(), f.rule()),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_produces_protocol_json_that_parses() {
        let input = InputBuilder::new()
            .plugin("p")
            .file("a.yaml", FileKind::ParamYaml, "x: 1")
            .node(
                NodeSpec::new("pkg", "drv")
                    .name("drv")
                    .namespace("robot/")
                    .param("rate", 5)
                    .remap("/robot/scan", "/front/scan")
                    .implementation(Implementation::External),
            )
            .build();
        assert_eq!(input.plugin, "p");
        assert_eq!(input.files[0].kind, FileKind::ParamYaml);
        let n = &input.graph.launch_files[0].nodes[0];
        assert_eq!(n.fq_name.as_deref(), Some("/robot/drv"));
        assert_eq!(n.param("rate").unwrap().value, serde_json::json!(5));
        assert_eq!((n.declared_at.line, n.declared_at.column), (1, 1));
        assert!(!n.endpoints_complete);
        assert!(!input.graph.launch_files[0].is_complete());
    }

    #[test]
    fn an_empty_builder_sends_no_launch_files() {
        assert!(InputBuilder::new().build().graph.launch_files.is_empty());
        assert_eq!(
            InputBuilder::new()
                .partial()
                .build()
                .graph
                .launch_files
                .len(),
            1
        );
    }

    #[test]
    fn options_params_manifests_and_output_reach_the_rule() {
        let at = At::new("p/package.xml", 1, 1);
        let input = InputBuilder::new()
            .option("max", 3)
            .params_file(ParamFile {
                path: "p/config/a.yaml".into(),
                sections: Vec::new(),
            })
            .manifest(Manifest {
                path: at.path.clone(),
                name: "p".into(),
                dir: "p".into(),
                build_type: crate::BuildType::AmentPython,
                depends: Vec::new(),
            });
        let plugin = Plugin::new().rule(crate::RuleInfo::new("r", "s"));
        let out = input.output(&plugin, |i| {
            assert_eq!(i.options["max"], 3);
            assert_eq!(i.params.len(), 1);
            crate::debug!("{} manifests", i.manifests.len());
            vec![Finding::on(&at, "r", "m"), Finding::on(&at, "r", "again")]
        });
        assert_eq!(summary(&out.findings), ["p/package.xml:1:1 r"]);
        assert_eq!(out.rules.len(), 1);
        assert_eq!(out.log, ["1 manifests"]);
    }

    #[test]
    fn summary_formats_each_position_shape() {
        let f = [
            Finding::new("a", "r", "m").at(2, 3),
            Finding::new("b", "r", "m").at_line(4),
            Finding::new("c", "r", "m"),
        ];
        assert_eq!(summary(&f), ["a:2:3 r", "b:4 r", "c r"]);
    }
}
