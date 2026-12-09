//! Example rosfix rule plugin, built on the `rosfix-plugin` SDK.
//!
//! Topic names should be lowercase snake_case (the ROS 2 naming conventions): every
//! segment of the resolved name starts with a lowercase letter and holds only lowercase
//! letters, digits and underscores. Mixed-case names such as `/imageRaw` are easy to
//! mistype in a remap, and the mismatch only shows up at run time as silence.
//!
//! Each finding points at the other ends of the topic, and, when the name is written as
//! a string literal on the reported line, proposes renaming it.

use rosfix_plugin::{At, Finding, Fix, Input, NodeEndpoint, Plugin, RuleInfo, Topic};
use std::process::ExitCode;

const RULE: &str = "topic-not-snake-case";
/// rosfix accepts at most 10 related locations per finding.
const MAX_RELATED: usize = 10;

fn plugin() -> Plugin {
    Plugin::new().rule(RuleInfo::new(
        RULE,
        "Topic name is not lowercase snake_case",
    ))
}

fn main() -> ExitCode {
    plugin().run(rule)
}

fn rule(input: &Input) -> Vec<Finding> {
    // The same source endpoint appears once per launch file that starts its node; the
    // SDK drops the repeated findings.
    let mut findings = Vec::new();
    for launch in &input.graph.launch_files {
        for topic in launch.topics() {
            if is_snake_case(topic.name) {
                continue;
            }
            for (_, e) in topic.publishers.iter().chain(&topic.subscriptions) {
                let mut f = Finding::on(
                    &e.at,
                    RULE,
                    format!("topic `{}` is not lowercase snake_case", topic.name),
                )
                .help("rename it, or remap it in the launch file, to lowercase_with_underscores");
                for (at, what) in other_ends(&topic, &e.at) {
                    f = f.related(at, what);
                }
                if let Some(fix) = rename(input, &e.at, topic.name) {
                    f = f.fix(fix);
                }
                findings.push(f);
            }
        }
    }
    findings
}

/// The other endpoints of `topic`, labelled, at most [`MAX_RELATED`].
fn other_ends<'a>(topic: &'a Topic<'a>, me: &'a At) -> impl Iterator<Item = (&'a At, String)> {
    let label = |verb: &'static str| {
        move |(n, e): &NodeEndpoint<'a>| {
            let who = n
                .fq_name
                .as_deref()
                .or(n.executable.as_deref())
                .unwrap_or("a node");
            (&e.at, format!("{verb} by `{who}`"))
        }
    };
    topic
        .publishers
        .iter()
        .map(label("published"))
        .chain(topic.subscriptions.iter().map(label("subscribed")))
        .filter(move |(at, _)| *at != me)
        .take(MAX_RELATED)
}

/// A fix renaming the last segment of `name`, when it is written as a string literal on
/// the endpoint's line in a file the plugin was sent.
fn rename(input: &Input, at: &At, name: &str) -> Option<Fix> {
    let file = input.file(&at.path)?;
    let last = name.rsplit('/').next()?;
    let new = to_snake_case(last)?;
    let quoted = format!("\"{last}\"");
    let start = file
        .text
        .match_indices(&quoted)
        .map(|(i, _)| i + 1)
        .find(|&i| file.at_byte(i).line == at.line)?;
    let (a, b) = file.span(start, start + last.len());
    Some(Fix::new(format!("rename `{last}` to `{new}`")).replace(&a, &b, new))
}

fn is_snake_case(name: &str) -> bool {
    name.split('/').filter(|s| !s.is_empty()).all(|seg| {
        seg.starts_with(|c: char| c.is_ascii_lowercase())
            && seg
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    })
}

/// `imageRaw` -> `image_raw`, `scan-front` -> `scan_front`; `None` when no valid
/// snake_case name follows (a leading digit, other characters).
fn to_snake_case(seg: &str) -> Option<String> {
    let mut out = String::new();
    for c in seg.chars() {
        match c {
            'A'..='Z' => {
                if !out.is_empty() && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(c.to_ascii_lowercase());
            }
            '-' => out.push('_'),
            'a'..='z' | '0'..='9' | '_' => out.push(c),
            _ => return None,
        }
    }
    is_snake_case(&out).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosfix_plugin::testing::{summary, EndpointSpec, InputBuilder, NodeSpec};
    use rosfix_plugin::{EndpointKind, FileKind};

    #[test]
    fn segments_must_be_lowercase_snake_case() {
        assert!(is_snake_case("/robot/scan_front"));
        assert!(is_snake_case("/cam1/image_raw"));
        assert!(!is_snake_case("/robot/imageRaw"));
        assert!(!is_snake_case("/robot/2d_scan"));
        assert!(!is_snake_case("/robot/scan-front"));
    }

    #[test]
    fn names_convert_to_snake_case_when_possible() {
        assert_eq!(to_snake_case("imageRaw").as_deref(), Some("image_raw"));
        assert_eq!(to_snake_case("ImageRaw").as_deref(), Some("image_raw"));
        assert_eq!(to_snake_case("scan-front").as_deref(), Some("scan_front"));
        assert_eq!(to_snake_case("2dScan"), None);
        assert_eq!(to_snake_case("scan.front"), None);
    }

    #[test]
    fn each_offending_endpoint_is_reported_once_with_the_other_ends() {
        let pub_at = At::new("cam/src/driver.cpp", 12, 15);
        let sub_at = At::new("viz/v.py", 4, 9);
        let findings = InputBuilder::new()
            .node(
                NodeSpec::new("cam", "driver")
                    .name("driver")
                    .endpoint(EndpointSpec::publisher("/imageRaw").at(pub_at.clone()))
                    .endpoint(EndpointSpec::publisher("/image_raw"))
                    .endpoint(EndpointSpec::new(EndpointKind::ServiceServer, "/Reset")),
            )
            .node(
                NodeSpec::new("viz", "viewer")
                    .endpoint(EndpointSpec::subscription("/imageRaw").at(sub_at.clone())),
            )
            .check(rule);
        // Services are not topics, so `/Reset` is out of scope.
        assert_eq!(
            summary(&findings),
            [
                "cam/src/driver.cpp:12:15 topic-not-snake-case",
                "viz/v.py:4:9 topic-not-snake-case"
            ]
        );
        let r = findings[0].related_locations();
        assert_eq!(r.len(), 1);
        assert_eq!(
            (r[0].path.as_str(), r[0].message.as_str()),
            ("viz/v.py", "subscribed by `viewer`")
        );
        assert_eq!(
            findings[1].related_locations()[0].message,
            "published by `/driver`"
        );
        // The source files were not sent, so there is nothing to rename.
        assert!(findings[0].proposed_fix().is_none());
    }

    #[test]
    fn a_literal_on_the_reported_line_gets_a_rename_fix() {
        let src = "// \"imageRaw\" in a comment above\n  pub_ = create_publisher<Image>(\"imageRaw\", 10);\n";
        let findings = InputBuilder::new()
            .file("cam/src/driver.cpp", FileKind::Cpp, src)
            .node(NodeSpec::new("cam", "driver").endpoint(
                EndpointSpec::publisher("/front/imageRaw").at(At::new("cam/src/driver.cpp", 2, 10)),
            ))
            .check(rule);
        let fix = findings[0].proposed_fix().expect("fix");
        assert_eq!(fix.description, "rename `imageRaw` to `image_raw`");
        let e = &fix.edits[0];
        assert_eq!((e.line, e.column, e.end_line, e.end_column), (2, 35, 2, 43));
        assert_eq!(e.text, "image_raw");
    }
}
