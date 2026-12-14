//! Client-library agent: rclcpp/rclpy calls that throw, hang or silently misbehave.
//!
//! - K001 `shared_from_this()` in a constructor (C++): no shared_ptr owns the object yet,
//!   so it throws `std::bad_weak_ptr` and the node never starts.
//! - K002 an rclpy service callback that never returns the response: rclpy sends `None`,
//!   which fails, and the client never gets a reply.
//! - K003 an rclpy action execute callback that never calls `succeed()`, `abort()` or
//!   `canceled()` on the goal handle: rclpy logs "Goal state not set, assuming aborted" and
//!   the client sees ABORTED even when the work succeeded.
//! - K004 an rclpy action execute callback that checks `is_cancel_requested`, on a server
//!   without `cancel_callback`: the default callback rejects every cancel request.
//! - K005 rclpy `create_publisher` / `create_subscription` without a QoS argument (rclpy has
//!   no default): TypeError at startup.
//! - K006 a timer with a zero period: accepted, then it fires continuously and keeps a CPU
//!   core busy.
//!
//! The facts come from the C++ and Python extractors; test paths are skipped.

use super::{Agent, Context};
use crate::diag::Diagnostic;
use crate::facts::{ApiKind, CallbackKind};
use crate::source::FileId;

pub struct ApiAgent;

impl Agent for ApiAgent {
    fn id(&self) -> &'static str {
        "api"
    }
    fn title(&self) -> &'static str {
        "Client-library misuse (rclcpp, rclpy)"
    }
    fn inputs(&self) -> &'static [crate::workspace::FileKind] {
        use crate::workspace::FileKind as K;
        &[K::Cpp, K::Python]
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.ix.code.values().any(|c| {
            !c.api_findings.is_empty()
                || c.nodes
                    .iter()
                    .flat_map(|n| &n.callbacks)
                    .any(|cb| cb.period_ms == Some(0.0))
        })
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        let mut files: Vec<&FileId> = cx.ix.code.keys().collect();
        files.sort();
        for &fid in files {
            if cx.config.is_test_path(&cx.ix.file(fid).rel_path) {
                continue;
            }
            let facts = &cx.ix.code[&fid];
            for f in &facts.api_findings {
                let d = &f.detail;
                let (rule, msg, help) = match f.kind {
                    ApiKind::SharedFromThisInCtor => (
                        "K001",
                        format!(
                            "`shared_from_this()` in the constructor of `{d}`: no shared_ptr owns the object yet, so it throws `std::bad_weak_ptr` and the node never starts"
                        ),
                        "Move the code into a method called after construction (for example an `init()` called after `std::make_shared`), or into a timer or lifecycle callback.",
                    ),
                    ApiKind::ServiceNoReturn => (
                        "K002",
                        format!(
                            "service callback `{d}` never returns the response, so rclpy cannot send it and the client never gets a reply"
                        ),
                        "End the callback with `return response`.",
                    ),
                    ApiKind::ActionNoTerminalState => (
                        "K003",
                        format!(
                            "action execute callback `{d}` never calls `succeed()`, `abort()` or `canceled()` on the goal handle; rclpy logs \"Goal state not set, assuming aborted\" and the client sees ABORTED"
                        ),
                        "Call `goal_handle.succeed()` (or `abort()` / `canceled()`) before returning the result.",
                    ),
                    ApiKind::ActionCancelRejected => (
                        "K004",
                        format!(
                            "action execute callback `{d}` checks `is_cancel_requested`, but the server has no `cancel_callback`, and the default one rejects every cancel request"
                        ),
                        "Pass `cancel_callback=lambda goal_handle: CancelResponse.ACCEPT` (or your own) to `ActionServer`.",
                    ),
                    ApiKind::MissingQos => (
                        "K005",
                        format!(
                            "`{d}` without a QoS argument: rclpy has no default, so this raises TypeError at startup"
                        ),
                        "Pass a history depth (`10`) or a `QoSProfile`, e.g. `create_publisher(String, 'chatter', 10)`.",
                    ),
                };
                out.push(Diagnostic::new(rule, f.loc, msg).help(help));
            }
            // A zero-period timer the file cancels is a one-shot "run soon" trigger.
            let text = &cx.ix.file(fid).text;
            let one_shot = text.contains("cancel()") || text.contains("destroy_timer(");
            for cb in facts.nodes.iter().flat_map(|n| &n.callbacks).filter(|cb| {
                cb.kind == CallbackKind::Timer && cb.period_ms == Some(0.0) && !one_shot
            }) {
                out.push(
                    Diagnostic::new("K006", cb.loc, "this timer has a period of 0, so it fires continuously and keeps a CPU core busy")
                        .help("Use the intended period; for work that should run once, call it directly or cancel the timer in its callback."),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    #[test]
    fn api_checks() {
        let py = r#"import rclpy
from rclpy.node import Node
from rclpy.action import ActionServer
class N(Node):
    def __init__(self):
        super().__init__('n')
        self.pub = self.create_publisher(String, 'chatter')
        self.ok = self.create_publisher(String, 'ok', 10)
        self.srv = self.create_service(Trigger, 'reset', self.on_reset)
        self.srv2 = self.create_service(Trigger, 'fine', self.on_fine)
        self.act = ActionServer(self, Fib, 'fib', self.execute)
        self.act2 = ActionServer(self, Fib, 'fib2', self.execute2)
        self.t = self.create_timer(0.0, self.tick)
    def on_reset(self, req, resp):
        resp.success = True
    def on_fine(self, req, resp):
        return resp
    def execute(self, goal_handle):
        while not goal_handle.is_cancel_requested:
            pass
        return Fib.Result()
    def execute2(self, goal_handle):
        goal_handle.succeed()
        return Fib.Result()
    def tick(self):
        pass
"#;
        let cpp = r#"#include <rclcpp/rclcpp.hpp>
class C : public rclcpp::Node {
public:
  C() : Node("c") {
    auto self = shared_from_this();
    timer_ = create_wall_timer(std::chrono::seconds(1), [this]() { auto s = shared_from_this(); });
  }
  rclcpp::TimerBase::SharedPtr timer_;
};
"#;
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
            ("p/p/n.py", py),
            ("p/src/c.cpp", cpp),
        ]);
        let mut rules: Vec<&str> = d
            .iter()
            .map(|x| x.rule)
            .filter(|r| r.starts_with('K'))
            .collect();
        rules.sort();
        // One of each: the lambda's shared_from_this, `on_fine`, `execute2` and the publisher
        // with a depth are not reported.
        assert_eq!(
            rules,
            ["K001", "K002", "K003", "K004", "K005", "K006"],
            "{d:#?}"
        );
    }
}
