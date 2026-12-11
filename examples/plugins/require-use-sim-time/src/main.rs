//! Example rosfix rule plugin, built on the `rosfix-plugin` SDK.
//!
//! A team policy for simulation stacks: every node a launch file starts must set
//! `use_sim_time` explicitly. A node that silently falls back to wall time while the
//! rest of the system runs on `/clock` produces stale transforms and dropped messages.

use rosfix_plugin::{run, Finding, Input};
use std::process::ExitCode;

fn main() -> ExitCode {
    run(rule)
}

fn rule(input: &Input) -> Vec<Finding> {
    // A launch file included by two analysed launch files lists its nodes under both;
    // the SDK drops the repeated findings.
    input
        .graph
        .nodes()
        .filter(|n| n.param("use_sim_time").is_none())
        .map(|n| {
            let who = n
                .fq_name
                .clone()
                .or_else(|| n.executable.clone())
                .unwrap_or_else(|| "node".into());
            Finding::on(
                &n.declared_at,
                "use-sim-time-unset",
                format!("`{who}` does not set use_sim_time"),
            )
            .help("add `use_sim_time` to the node's parameters (usually from a launch argument)")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosfix_plugin::testing::{summary, InputBuilder, NodeSpec};

    #[test]
    fn nodes_without_use_sim_time_are_reported() {
        let findings = InputBuilder::new()
            .node(NodeSpec::new("cam", "driver").name("cam"))
            .node(NodeSpec::new("nav", "planner").param("use_sim_time", true))
            .node(
                NodeSpec::new("viz", "viewer")
                    .param("use_sim_time", rosfix_plugin::serde_json::Value::Null),
            )
            .check(rule);
        // A non-literal value (a launch substitution arrives as null) still counts as set.
        assert_eq!(
            summary(&findings),
            ["pkg/launch/test.launch.py:1:1 use-sim-time-unset"]
        );
        assert_eq!(findings[0].message(), "`/cam` does not set use_sim_time");
    }

    #[test]
    fn a_declaration_seen_twice_is_reported_once() {
        let at = rosfix_plugin::At::new("pkg/launch/common.launch.py", 4, 9);
        let findings = InputBuilder::new()
            .node(NodeSpec::new("cam", "driver").declared_at(at.clone()))
            .node(NodeSpec::new("cam", "driver").declared_at(at))
            .check(rule);
        assert_eq!(findings.len(), 1);
    }
}
