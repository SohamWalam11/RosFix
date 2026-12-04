//! Example rosfix rule plugin, built on the `rosfix-plugin` SDK.
//!
//! Reports IPv4 addresses written directly into launch and parameter files. Such
//! addresses break when the robot moves to another network; a launch argument or a
//! parameter keeps them configurable. Loopback (127.x.x.x) and 0.0.0.0 are always
//! allowed; more prefixes can be allowed in rosfix.toml:
//!
//! ```toml
//! [[plugins]]
//! path = "tools/no_hardcoded_ip.wasm"
//! options = { allow = ["10.0.0."] }
//! ```

use rosfix_plugin::{debug, FileKind, Finding, Input, Plugin, RuleInfo, Severity};
use serde::Deserialize;
use std::process::ExitCode;

const RULE: &str = "hardcoded-ipv4";

const KINDS: &[FileKind] = &[
    FileKind::LaunchPy,
    FileKind::LaunchXml,
    FileKind::LaunchYaml,
    FileKind::ParamYaml,
];

/// `options` in rosfix.toml.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Options {
    /// Address prefixes that may be hard-coded, such as `10.0.0.`.
    allow: Vec<String>,
}

fn plugin() -> Plugin {
    Plugin::new().rule(
        RuleInfo::new(
            RULE,
            "IPv4 address hard-coded in a launch or parameter file",
        )
        .severity(Severity::Warning),
    )
}

fn main() -> ExitCode {
    plugin().run(rule)
}

fn rule(input: &Input) -> Vec<Finding> {
    let options: Options = match input.options() {
        Ok(o) => o,
        // A bad option is a configuration error; report it instead of guessing.
        Err(e) => panic!("{e}"),
    };
    let mut findings = Vec::new();
    for f in input.files.iter().filter(|f| KINDS.contains(&f.kind)) {
        let before = findings.len();
        for t in f.tokens(|c| c.is_ascii_digit() || c == '.') {
            if !is_ipv4(t.text) || allowed(t.text, &options.allow) {
                continue;
            }
            findings.push(
                Finding::on(
                    &f.at_byte(t.start),
                    RULE,
                    format!("IPv4 address `{}` is hard-coded", t.text),
                )
                .help("pass it as a launch argument or parameter so the robot can change networks"),
            );
        }
        debug!("{}: {} address(es)", f.path, findings.len() - before);
    }
    findings
}

fn allowed(addr: &str, extra: &[String]) -> bool {
    addr.starts_with("127.") || addr == "0.0.0.0" || extra.iter().any(|p| addr.starts_with(p))
}

fn is_ipv4(token: &str) -> bool {
    let parts: Vec<&str> = token.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u16>().is_ok_and(|n| n <= 255))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosfix_plugin::testing::{summary, InputBuilder};

    fn addresses(text: &str, allow: &[&str]) -> Vec<String> {
        let mut input = InputBuilder::new().file("c.yaml", FileKind::ParamYaml, text);
        if !allow.is_empty() {
            input = input.option("allow", allow.to_vec());
        }
        input
            .check(rule)
            .iter()
            .map(|f| f.message().split('`').nth(1).unwrap().to_owned())
            .collect()
    }

    #[test]
    fn finds_addresses_but_not_versions_or_loopback() {
        let text = "a='192.168.1.20' b=1.2.3 c=127.0.0.1 d=10.0.0.300 e=0.0.0.0 f=10.1.2.3";
        assert_eq!(addresses(text, &[]), ["192.168.1.20", "10.1.2.3"]);
    }

    #[test]
    fn options_allow_more_prefixes() {
        let text = "a: 10.0.0.7\nb: 10.1.0.7\n";
        assert_eq!(addresses(text, &["10.0."]), ["10.1.0.7"]);
    }

    #[test]
    #[should_panic(expected = "invalid `options`")]
    fn unknown_options_are_rejected() {
        InputBuilder::new().option("alow", vec!["10."]).check(rule);
    }

    #[test]
    fn reports_launch_and_param_files_only_with_declared_rule_and_log() {
        let out = InputBuilder::new()
            .file("c.yaml", FileKind::ParamYaml, "a:\n  host: 10.0.0.7\n")
            .file("n.cpp", FileKind::Cpp, "// 10.0.0.8")
            .file("l.launch.py", FileKind::LaunchPy, "ip = 'é 192.168.1.20'")
            .output(&plugin(), rule);
        // Columns count characters: `é` is one column, two bytes.
        assert_eq!(
            summary(&out.findings),
            [
                "c.yaml:2:9 hardcoded-ipv4",
                "l.launch.py:1:9 hardcoded-ipv4"
            ]
        );
        assert_eq!(out.rules[0].id, RULE);
        assert_eq!(
            out.log,
            ["c.yaml: 1 address(es)", "l.launch.py: 1 address(es)"]
        );
    }
}
