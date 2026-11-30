//! Executor agent: callbacks that block on work only their own executor can do.

use super::{Agent, Context};
use crate::diag::Diagnostic;
use crate::facts::*;
use crate::source::{FileId, Loc};
use std::collections::HashSet;

pub struct ExecutorAgent;

impl Agent for ExecutorAgent {
    fn id(&self) -> &'static str {
        "executor"
    }
    fn title(&self) -> &'static str {
        "Executor deadlocks and blocking callbacks"
    }
    fn inputs(&self) -> &'static [crate::workspace::FileKind] {
        // Node code, the package files that say which executor a package uses, and (for
        // E004) the launch graph: which nodes run together, their namespaces and remaps.
        super::GRAPH_INPUTS
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.ix
            .code
            .values()
            .any(|c| !c.blocking.is_empty() || !c.dropped_handles.is_empty())
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        let mut files: Vec<&FileId> = cx.ix.code.keys().collect();
        files.sort();
        // Workspace wrappers named like the rclcpp calls (`Led::create_subscription(...)`)
        // keep the handle themselves.
        let defined: HashSet<&str> = cx
            .ix
            .code
            .values()
            .flat_map(|c| c.functions.iter().map(|f| f.name.as_str()))
            .collect();
        for &fid in files {
            let rel = &cx.ix.file(fid).rel_path;
            if cx.config.is_test_path(rel) {
                continue;
            }
            let facts = &cx.ix.code[&fid];
            for imp in &facts.nodes {
                check_node(cx, fid, imp, out);
            }
            for h in facts
                .dropped_handles
                .iter()
                .filter(|h| !defined.contains(h.call.as_str()))
            {
                let what = match h.call.as_str() {
                    "create_subscription" | "create_generic_subscription" => "subscription",
                    "create_wall_timer" | "create_timer" => "timer",
                    "create_service" => "service",
                    "create_server" => "action server",
                    _ => "parameter callback",
                };
                let msg = match &h.local {
                    None => format!(
                        "the {what} returned by `{}` is discarded, so it is destroyed at once and its callback never runs",
                        h.call
                    ),
                    Some(v) => format!(
                        "the {what} returned by `{}` is kept only in the local `{v}`, so it is destroyed when the function returns and its callback never runs",
                        h.call
                    ),
                };
                out.push(
                    Diagnostic::new("E003", h.loc, msg)
                        .help("store the returned pointer in a member variable of the node (for example `sub_ = create_subscription<...>(...)`)"),
                );
            }
        }
        cross_node_deadlocks(cx, out);
    }
}

// ------------------------------------------------------------------ E004: cross-node deadlock

/// What can run only one callback at a time: a node on a single-threaded executor, or one
/// mutually exclusive callback group of a node on a multi-threaded executor.
type Unit = (usize, String);

/// A callback in `from` blocks until a service whose callback runs in `to` answers.
struct WaitEdge {
    from: Unit,
    to: Unit,
    /// The blocking call.
    at: Loc,
    service: String,
    server_at: Loc,
}

fn resolve_service(n: &crate::resolve::NodeInstance, written: &str) -> Option<String> {
    let node = n.name.as_deref()?;
    let name = crate::resolve::expand_name(written, &n.namespace, node);
    Some(
        n.remaps
            .iter()
            .find(|(from, _, _)| *from == name)
            .map(|(_, to, _)| to.clone())
            .unwrap_or(name),
    )
}

/// The unit a callback in `group` occupies, or None when it never blocks other callbacks
/// (a reentrant group, or a group served by a dedicated executor).
fn unit_of(ni: usize, imp: &NodeImpl, group: Option<&str>, exec: ExecutorKind) -> Option<Unit> {
    if let Some(g) = group {
        let reentrant = imp
            .groups
            .iter()
            .any(|d| d.var == g && d.kind == GroupKind::Reentrant);
        if reentrant || imp.dedicated_groups.iter().any(|d| d == g) {
            return None;
        }
    }
    // An unknown executor is treated per callback group, which reports less.
    Some(match exec {
        ExecutorKind::SingleThreaded => (ni, "*".to_string()),
        _ => (ni, group.unwrap_or("default").to_string()),
    })
}

/// E004: nodes that call each other's services synchronously from callbacks, in a cycle, wait
/// for each other forever. Each side looks fine on its own (E001 checks one node), so this
/// needs the launch graph: which nodes run together, and what their service names resolve to.
fn cross_node_deadlocks(cx: &Context, out: &mut Vec<Diagnostic>) {
    let mut reported: HashSet<Loc> = HashSet::new();
    for g in &cx.graph.roots {
        // Service servers in this launch graph: resolved name -> (instance, unit, location).
        let mut servers: Vec<(String, usize, Unit, Loc)> = Vec::new();
        let mut edges: Vec<WaitEdge> = Vec::new();
        let impls = |n: &crate::resolve::NodeInstance| {
            n.impls
                .iter()
                .filter(|(f, _)| !cx.config.is_test_path(&cx.ix.file(*f).rel_path))
                .map(|(f, i)| (*f, &cx.ix.code[f].nodes[*i]))
                .collect::<Vec<_>>()
        };
        for (ni, n) in g.nodes.iter().enumerate() {
            if n.impl_status != crate::resolve::ImplStatus::Resolved {
                continue;
            }
            for (f, imp) in impls(n) {
                let exec = package_executor(cx, f);
                for e in imp
                    .endpoints
                    .iter()
                    .filter(|e| e.kind == EndpointKind::ServiceServer)
                {
                    let (Some(w), Some(u)) = (&e.name, unit_of(ni, imp, e.group.as_deref(), exec))
                    else {
                        continue;
                    };
                    if let Some(name) = resolve_service(n, w) {
                        servers.push((name, ni, u, e.loc));
                    }
                }
            }
        }
        if servers.is_empty() {
            continue;
        }
        for (ni, n) in g.nodes.iter().enumerate() {
            if n.impl_status != crate::resolve::ImplStatus::Resolved {
                continue;
            }
            for (f, imp) in impls(n) {
                let exec = package_executor(cx, f);
                for cb in &imp.callbacks {
                    let Some(from) = unit_of(ni, imp, cb.group.as_deref(), exec) else {
                        continue;
                    };
                    for (bf, s, e, _) in callback_ranges(cx, f, imp, cb) {
                        let Some(c) = cx.ix.code.get(&bf) else {
                            continue;
                        };
                        for b in c
                            .blocking
                            .iter()
                            .filter(|b| b.loc.start >= s && b.loc.start < e)
                        {
                            let (BlockingKind::FutureWait { client: Some(var) }
                            | BlockingKind::SyncCall { client: Some(var) }) = &b.kind
                            else {
                                continue;
                            };
                            let Some(client) = imp.endpoints.iter().find(|x| {
                                x.kind == EndpointKind::ServiceClient
                                    && x.var.as_deref() == Some(var)
                            }) else {
                                continue;
                            };
                            let Some(service) =
                                client.name.as_deref().and_then(|w| resolve_service(n, w))
                            else {
                                continue;
                            };
                            for (name, sn, to, server_at) in &servers {
                                // Inside one node, E001 reports it.
                                if *name == service && *sn != ni {
                                    edges.push(WaitEdge {
                                        from: from.clone(),
                                        to: to.clone(),
                                        at: b.loc,
                                        service: service.clone(),
                                        server_at: *server_at,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        // Two-node cycles: A waits on B's unit, and a callback in that unit waits on A's.
        // (Longer cycles need three nodes calling around in a ring, which is rare.)
        for e1 in &edges {
            for e2 in edges
                .iter()
                .filter(|e2| e2.from == e1.to && e2.to == e1.from)
            {
                if !reported.insert(e1.at) || reported.contains(&e2.at) {
                    continue;
                }
                reported.insert(e2.at);
                let (a, b) = (&g.nodes[e1.from.0], &g.nodes[e1.to.0]);
                out.push(
                    Diagnostic::new(
                        "E004",
                        e1.at,
                        format!(
                            "this callback of {} waits for service `{}` of {}, whose callback in turn waits for service `{}` of {}, which can only run after this callback returns: both nodes wait forever",
                            a.display_name(),
                            e1.service,
                            b.display_name(),
                            e2.service,
                            a.display_name()
                        ),
                    )
                    .related(e2.at, format!("{} waits for `{}` here", b.display_name(), e2.service))
                    .related(e1.server_at, format!("`{}` is served here", e1.service))
                    .related(e2.server_at, format!("`{}` is served here", e2.service))
                    .help("Make one of the calls asynchronous (async_send_request with a response callback), or serve the service in a separate callback group on a MultiThreadedExecutor."),
                );
            }
        }
    }
}

/// Executor kind used for the package (MultiThreaded wins if any is created).
fn package_executor(cx: &Context, file: FileId) -> ExecutorKind {
    let pkg = cx.ix.file_pkg.get(file).copied().flatten();
    let mut kinds = HashSet::new();
    for (f, c) in &cx.ix.code {
        if cx.ix.file_pkg.get(*f).copied().flatten() == pkg && pkg.is_some() || *f == file {
            for e in &c.executors {
                kinds.insert(e.kind);
            }
        }
    }
    if kinds.contains(&ExecutorKind::MultiThreaded) {
        ExecutorKind::MultiThreaded
    } else if kinds.contains(&ExecutorKind::SingleThreaded) {
        ExecutorKind::SingleThreaded
    } else {
        ExecutorKind::Unknown
    }
}

/// Body ranges (file, start, end) executed by a callback, following member calls one level deep.
fn callback_ranges(
    cx: &Context,
    file: FileId,
    imp: &NodeImpl,
    cb: &Callback,
) -> Vec<(FileId, usize, usize, String)> {
    let pkg = cx.ix.file_pkg.get(file).copied().flatten();
    let find_fn = |name: &str| -> Vec<(FileId, usize, usize)> {
        let mut v = Vec::new();
        for (f, c) in &cx.ix.code {
            if *f != file && (pkg.is_none() || cx.ix.file_pkg.get(*f).copied().flatten() != pkg) {
                continue;
            }
            for fi in &c.functions {
                if fi.name == name
                    && (imp.class_name.is_none()
                        || fi.class == imp.class_name
                        || fi.class.is_none() && *f == file)
                {
                    v.push((*f, fi.start, fi.end));
                }
            }
        }
        v
    };
    let mut first: Vec<(FileId, usize, usize, String)> = match &cb.target {
        // Messages read "<kind> callback <label> …", e.g. "timer callback (lambda) sleeps".
        CallbackTarget::Inline { start, end } => vec![(file, *start, *end, "(lambda)".into())],
        CallbackTarget::Function(name) => find_fn(name)
            .into_iter()
            .map(|(f, s, e)| (f, s, e, format!("`{name}`")))
            .collect(),
    };
    // One level of member calls (e.g. a lambda that calls `this->handle(msg)`).
    let mut more = Vec::new();
    for (f, s, e, label) in &first {
        let Some(c) = cx.ix.code.get(f) else { continue };
        // Work handed to another thread (std::thread / std::async / threading.Thread) does not
        // run on the executor: do not follow calls out of such callbacks.
        let body = &cx.ix.file(*f).text[*s..(*e).min(cx.ix.file(*f).text.len())];
        if [
            "std::thread",
            "std::async",
            ".detach()",
            "threading.Thread",
            "run_in_executor",
        ]
        .iter()
        .any(|t| body.contains(t))
        {
            continue;
        }
        let called: HashSet<&str> = c
            .call_sites
            .iter()
            .filter(|(_, p)| p >= s && p < e)
            .map(|(n, _)| n.as_str())
            .collect();
        for name in called {
            for (f2, s2, e2) in find_fn(name) {
                if !first.iter().any(|x| x.0 == f2 && x.1 == s2) {
                    more.push((f2, s2, e2, format!("{label} → `{name}`")));
                }
            }
        }
    }
    first.extend(more);
    first
}

fn check_node(cx: &Context, file: FileId, imp: &NodeImpl, out: &mut Vec<Diagnostic>) {
    if imp.callbacks.is_empty() {
        return;
    }
    let exec = package_executor(cx, file);
    let no_groups = imp.groups.is_empty();
    let reentrant: HashSet<&str> = imp
        .groups
        .iter()
        .filter(|g| g.kind == GroupKind::Reentrant)
        .map(|g| g.var.as_str())
        .collect();
    let mut seen: HashSet<Loc> = HashSet::new();
    for cb in &imp.callbacks {
        for (f, s, e, label) in callback_ranges(cx, file, imp, cb) {
            let Some(c) = cx.ix.code.get(&f) else {
                continue;
            };
            for b in c
                .blocking
                .iter()
                .filter(|b| b.loc.start >= s && b.loc.start < e)
            {
                if !seen.insert(b.loc) {
                    continue;
                }
                if let Some(d) = judge(imp, cb, b, exec, no_groups, &reentrant, &label) {
                    out.push(d.related(cb.loc, "callback registered here"));
                }
            }
        }
    }
}

fn judge(
    imp: &NodeImpl,
    cb: &Callback,
    b: &BlockingCall,
    exec: ExecutorKind,
    no_groups: bool,
    reentrant: &HashSet<&str>,
    label: &str,
) -> Option<Diagnostic> {
    let cb_kind = match cb.kind {
        CallbackKind::Subscription => "subscription callback",
        CallbackKind::Timer => "timer callback",
        CallbackKind::Service => "service callback",
        CallbackKind::Action => "action callback",
    };
    match &b.kind {
        // An action's execute callback runs as an executor task outside the callback group
        // (rclpy); on a MultiThreadedExecutor its sleep blocks no other callback.
        BlockingKind::Sleep if cb.kind == CallbackKind::Action && exec == ExecutorKind::MultiThreaded => None,
        BlockingKind::Sleep => Some(Diagnostic::new(
            "E002",
            b.loc,
            format!("{cb_kind} {label} sleeps; every other callback on this executor thread waits meanwhile"),
        )),
        BlockingKind::Spin { executor: None } => Some(
            Diagnostic::new(
                "E001",
                b.loc,
                format!("{cb_kind} {label} spins the node from inside one of its own callbacks; the node is already being spun, so this deadlocks or throws"),
            )
            .help("Send the request asynchronously and handle the response in a callback (or a separate callback group on a MultiThreadedExecutor)."),
        ),
        BlockingKind::Spin { executor: Some(_) } => {
            // Spinning a dedicated executor that owns a separate callback group is the standard safe pattern.
            if !imp.dedicated_groups.is_empty() {
                return None;
            }
            None
        }
        BlockingKind::FutureWait { client } | BlockingKind::SyncCall { client } => {
            let client_ep = client.as_ref().and_then(|c| imp.endpoints.iter().find(|e| e.var.as_deref() == Some(c.as_str())));
            let client_group = client_ep.and_then(|e| e.group.clone());
            if client_group.as_ref().is_some_and(|g| imp.dedicated_groups.contains(g)) {
                return None;
            }
            let same_group = match (&cb.group, &client_group) {
                (None, None) => client_ep.is_some() || no_groups,
                (Some(a), Some(b)) => a == b && !reentrant.contains(a.as_str()),
                _ => false,
            };
            let what = if matches!(b.kind, BlockingKind::SyncCall { .. }) { "a synchronous service call" } else { "a blocking wait on a request future" };
            let client_txt = client.as_deref().map(|c| format!(" (client `{c}`)")).unwrap_or_default();
            if same_group {
                return Some(
                    Diagnostic::new(
                        "E001",
                        b.loc,
                        format!("{cb_kind} {label} makes {what}{client_txt}, but the response is delivered through the same callback group: this deadlocks"),
                    )
                    .help("Use `async_send_request` with a response callback, or create the client in a separate callback group and spin with a MultiThreadedExecutor."),
                );
            }
            if exec == ExecutorKind::SingleThreaded && client_ep.is_some() {
                return Some(
                    Diagnostic::new(
                        "E001",
                        b.loc,
                        format!("{cb_kind} {label} makes {what}{client_txt}; the client has its own callback group, but the node runs on a single-threaded executor, so the response is never processed"),
                    )
                    .help("Spin this node with a MultiThreadedExecutor, or make the call asynchronous."),
                );
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {

    fn two_node_workspace(ping_group: &str, ping_blocks: bool) -> Vec<(String, String)> {
        let node = |name: &str, serves: &str, calls: &str, srv_group: &str, srv_blocks: bool| {
            format!(
                r#"#include <rclcpp/rclcpp.hpp>
class {name}Node : public rclcpp::Node {{
public:
  {name}Node() : Node("{lower}") {{
    cg_client_ = create_callback_group(rclcpp::CallbackGroupType::MutuallyExclusive);
    cg_srv_ = create_callback_group(rclcpp::CallbackGroupType::MutuallyExclusive);
    client_ = create_client<std_srvs::srv::Trigger>("{calls}", rclcpp::ServicesQoS(), cg_client_);
    srv_ = create_service<std_srvs::srv::Trigger>("{serves}", std::bind(&{name}Node::on_srv, this, std::placeholders::_1, std::placeholders::_2), rclcpp::ServicesQoS(), {srv_group});
    timer_ = create_wall_timer(std::chrono::seconds(1), std::bind(&{name}Node::on_timer, this));
  }}
  void on_srv(const std::shared_ptr<std_srvs::srv::Trigger::Request>, std::shared_ptr<std_srvs::srv::Trigger::Response>) {{
    {srv_body}
  }}
  void on_timer() {{
    auto f = client_->async_send_request(std::make_shared<std_srvs::srv::Trigger::Request>());
    f.wait();
  }}
  rclcpp::CallbackGroup::SharedPtr cg_client_, cg_srv_;
  rclcpp::Client<std_srvs::srv::Trigger>::SharedPtr client_;
  rclcpp::Service<std_srvs::srv::Trigger>::SharedPtr srv_;
  rclcpp::TimerBase::SharedPtr timer_;
}};
int main(int argc, char ** argv) {{
  rclcpp::init(argc, argv);
  rclcpp::executors::MultiThreadedExecutor exec;
  exec.add_node(std::make_shared<{name}Node>());
  exec.spin();
}}
"#,
                lower = name.to_lowercase(),
                srv_body = if srv_blocks {
                    "auto f = client_->async_send_request(std::make_shared<std_srvs::srv::Trigger::Request>());
    f.wait();"
                } else {
                    "// answers at once"
                }
            )
        };
        let pkg = |n: &str| {
            format!(
                "<package format=\"3\"><name>{n}</name><version>0.0.0</version><description>d</description>                 <maintainer email=\"a@b.c\">a</maintainer><license>MIT</license><depend>rclcpp</depend>                 <depend>std_srvs</depend><exec_depend>launch_ros</exec_depend>                 <export><build_type>ament_cmake</build_type></export></package>"
            )
        };
        let cmake = |n: &str| {
            format!(
                "cmake_minimum_required(VERSION 3.8)
project({n})
find_package(rclcpp REQUIRED)
                 add_executable({n} src/{n}.cpp)
install(TARGETS {n} DESTINATION lib/${{PROJECT_NAME}})
                 install(DIRECTORY launch DESTINATION share/${{PROJECT_NAME}})
ament_package()
"
            )
        };
        let launch = r#"from launch import LaunchDescription
from launch_ros.actions import Node

def generate_launch_description():
    return LaunchDescription([
        Node(package='a', executable='a', name='a'),
        Node(package='b', executable='b', name='b'),
    ])
"#;
        vec![
            ("a/package.xml".into(), pkg("a")),
            ("b/package.xml".into(), pkg("b")),
            ("a/CMakeLists.txt".into(), cmake("a")),
            ("b/CMakeLists.txt".into(), cmake("b")),
            (
                "a/src/a.cpp".into(),
                node("A", "/ping", "/pong", ping_group, ping_blocks),
            ),
            (
                "b/src/b.cpp".into(),
                node("B", "/pong", "/ping", "nullptr", true),
            ),
            ("a/launch/both.launch.py".into(), launch.to_string()),
        ]
    }

    fn analyse(files: &[(String, String)]) -> Vec<crate::diag::Diagnostic> {
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        analyze_files(&refs)
    }

    #[test]
    fn cross_node_service_cycle_deadlocks() {
        // A's timer (default group) waits for B's /pong; B's /pong callback (default group)
        // waits for A's /ping, served in A's default group, which the timer is blocking.
        let d = analyse(&two_node_workspace("nullptr", true));
        let e4: Vec<_> = d.iter().filter(|x| x.rule == "E004").collect();
        assert!(!e4.is_empty(), "{d:#?}");
        assert!(
            e4[0].message.contains("/pong") && e4[0].message.contains("/ping"),
            "{}",
            e4[0].message
        );
        // Clients have their own groups on a MultiThreadedExecutor: no single-node E001.
        assert!(!d.iter().any(|x| x.rule == "E001"), "{d:#?}");
    }

    #[test]
    fn a_blocking_callback_in_the_serving_group_still_deadlocks() {
        // Moving /ping to its own group is not enough when its callback waits for B, whose
        // /pong group is held by B's timer waiting for /ping.
        let d = analyse(&two_node_workspace("cg_srv_", true));
        assert!(d.iter().any(|x| x.rule == "E004"), "{d:#?}");
    }

    #[test]
    fn serving_from_a_separate_group_breaks_the_cycle() {
        // A serves /ping from its own group and answers without waiting: B's calls to /ping
        // always get through, so nothing waits in a circle.
        let d = analyse(&two_node_workspace("cg_srv_", false));
        assert!(!d.iter().any(|x| x.rule == "E004"), "{d:#?}");
    }
    use crate::testutil::analyze_files;

    #[test]
    fn deadlock_in_default_group() {
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
            (
                "p/src/n.cpp",
                r#"
class N : public rclcpp::Node {
public:
  N() : Node("n") {
    client_ = create_client<std_srvs::srv::Trigger>("trigger");
    sub_ = create_subscription<std_msgs::msg::String>("in", 10, std::bind(&N::on_msg, this, std::placeholders::_1));
    timer_ = create_wall_timer(std::chrono::seconds(1), [this]() { helper(); });
  }
  void on_msg(const std_msgs::msg::String::SharedPtr) {
    auto f = client_->async_send_request(std::make_shared<std_srvs::srv::Trigger::Request>());
    f.wait();
  }
  void helper() { rclcpp::sleep_for(std::chrono::milliseconds(5)); }
};
int main() { rclcpp::spin(std::make_shared<N>()); }
"#,
            ),
        ]);
        assert!(d.iter().any(|x| x.rule == "E001"), "{d:#?}");
        assert!(d.iter().any(|x| x.rule == "E002"), "{d:#?}");
    }

    #[test]
    fn separate_group_with_mt_executor_is_fine() {
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
            (
                "p/src/n.cpp",
                r#"
class N : public rclcpp::Node {
public:
  N() : Node("n") {
    cb_group_ = create_callback_group(rclcpp::CallbackGroupType::MutuallyExclusive);
    client_ = create_client<std_srvs::srv::Trigger>("trigger", rmw_qos_profile_services_default, cb_group_);
    timer_ = create_wall_timer(std::chrono::seconds(1), std::bind(&N::tick, this));
  }
  void tick() { auto f = client_->async_send_request(req_); f.get(); }
};
int main() { rclcpp::executors::MultiThreadedExecutor ex; ex.add_node(std::make_shared<N>()); ex.spin(); }
"#,
            ),
        ]);
        assert!(!d.iter().any(|x| x.rule == "E001"), "{d:#?}");
    }

    #[test]
    fn python_sync_call() {
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name><export><build_type>ament_python</build_type></export></package>",
            ),
            (
                "p/p/n.py",
                "import rclpy\nfrom rclpy.node import Node\nclass N(Node):\n    def __init__(self):\n        super().__init__('n')\n        self.cli = self.create_client(T, 'srv')\n        self.t = self.create_timer(1.0, self.tick)\n    def tick(self):\n        self.cli.call(T.Request())\n",
            ),
        ]);
        assert!(d.iter().any(|x| x.rule == "E001"), "{d:#?}");
    }

    /// rclpy runs an action's execute callback as an executor task: with a
    /// MultiThreadedExecutor its sleep blocks nothing else (demos fibonacci_action_server).
    #[test]
    fn action_sleep_depends_on_executor() {
        let server = |main: &str| {
            format!(
                "import time\nimport rclpy\nfrom rclpy.node import Node\nfrom rclpy.action import ActionServer\nclass S(Node):\n    def __init__(self):\n        super().__init__('s')\n        self._a = ActionServer(self, Fib, 'fib', self.execute_callback)\n    def execute_callback(self, goal):\n        time.sleep(1)\n        return Fib.Result()\ndef main():\n    rclpy.init()\n    n = S()\n{main}\n"
            )
        };
        let pkg = (
            "p/package.xml",
            "<package format=\"3\"><name>p</name><export><build_type>ament_python</build_type></export></package>",
        );
        let mt = server(
            "    ex = rclpy.executors.MultiThreadedExecutor()\n    rclpy.spin(n, executor=ex)",
        );
        let d = analyze_files(&[pkg, ("p/p/s.py", &mt)]);
        assert!(d.iter().all(|x| x.rule != "E002"), "{d:#?}");
        let st = server("    rclpy.spin(n)");
        let d = analyze_files(&[pkg, ("p/p/s.py", &st)]);
        assert!(d.iter().any(|x| x.rule == "E002"), "{d:#?}");
    }
}
