//! `rosfix doctor`: checks the ROS 2 environment of the current shell.
//!
//! The workspace checks see what launch files put into a node's environment. Most
//! middleware problems come from the shell instead: a stale `setup.bash`, a mistyped
//! `RMW_IMPLEMENTATION`, a DDS profile that only allows shared memory. Those depend on the
//! machine, so they are reported here and never affect `rosfix check`.

use crate::agents::network::{
    KNOWN_RMW, ZENOH_FILE_VARS, ZENOH_VALUE_VARS, dds_config_paths, domain_id_valid,
    zenoh_value_problem,
};
use crate::util::closest;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Note,
    Warning,
    Error,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Ok => "ok",
            Level::Note => "note",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Check {
    /// The part of the report: `rosfix`, `tools` or `environment`.
    pub group: &'static str,
    pub level: Level,
    /// The variable, tool or topic the check is about.
    pub subject: String,
    pub message: String,
    pub help: Option<String>,
}

fn check(level: Level, subject: &str, message: impl Into<String>) -> Check {
    Check {
        group: "environment",
        level,
        subject: subject.to_string(),
        message: message.into(),
        help: None,
    }
}

impl Check {
    fn help(mut self, h: impl Into<String>) -> Self {
        self.help = Some(h.into());
        self
    }

    fn in_group(mut self, g: &'static str) -> Self {
        self.group = g;
        self
    }
}

// ---------------------------------------------------------------------------- rosfix and tools

/// What running a program said: not installed, ran but failed, or its trimmed stdout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    Missing,
    Failed(String),
    Ran(String),
}

/// Runs `program args` with a deadline. A program that cannot be started counts as missing.
pub fn probe(program: &str, args: &[&str]) -> Probe {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else {
        return Probe::Missing;
    };
    // `docker version` waits for the daemon; a stopped Docker Desktop can take a while.
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Probe::Failed("did not answer within 10 s".into());
            }
        }
    }
    match child.wait_with_output() {
        Ok(o) if o.status.success() => {
            Probe::Ran(String::from_utf8_lossy(&o.stdout).trim().to_string())
        }
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            let line = err
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("exited with an error");
            Probe::Failed(line.to_string())
        }
        Err(e) => Probe::Failed(e.to_string()),
    }
}

/// How to install a tool on this operating system.
fn install_hint(tool: &str) -> &'static str {
    let os = std::env::consts::OS;
    match (tool, os) {
        ("docker", "windows") => {
            "Install Docker Desktop (https://docs.docker.com/desktop/), or Docker Engine inside WSL2 (`sudo apt install docker.io`)."
        }
        ("docker", "macos") => "Install Docker Desktop (https://docs.docker.com/desktop/).",
        ("docker", _) => {
            "Install Docker Engine: `sudo apt install docker.io`, then `sudo usermod -aG docker $USER` and log in again."
        }
        ("colcon", _) => "Install colcon: `sudo apt install python3-colcon-common-extensions`.",
        ("rosdep", _) => {
            "Install rosdep: `sudo apt install python3-rosdep`, then `sudo rosdep init && rosdep update`."
        }
        _ => "",
    }
}

/// The newest release if it is newer than `current` (both `X.Y.Z`, a leading `v` allowed).
pub fn newer_release(current: &str, latest: &str) -> Option<String> {
    let parse = |s: &str| -> Option<Vec<u64>> {
        s.trim()
            .trim_start_matches('v')
            .split('.')
            .map(|p| p.parse().ok())
            .collect()
    };
    let (c, l) = (parse(current)?, parse(latest)?);
    (l > c).then(|| latest.trim().trim_start_matches('v').to_string())
}

/// Where the newest release is looked up (`api.github.com` is on the helper's allowlist).
const LATEST_RELEASE: &str = "https://api.github.com/repos/SohamWalam11/RosFix/releases/latest";

/// The tag of the newest published release, through the sandboxed `rosfix __fetch` helper.
/// Only this fixed URL is requested; nothing about the machine or workspace is sent.
pub fn latest_release() -> Result<String, String> {
    use crate::assist::online::{FetchRequest, run_helper};
    let resp = run_helper(
        &FetchRequest {
            texts: vec![LATEST_RELEASE.to_string()],
            ..Default::default()
        },
        std::time::Duration::from_secs(15),
    )?;
    let Some(body) = resp.texts.get(LATEST_RELEASE) else {
        return Err(resp
            .errors
            .first()
            .cloned()
            .unwrap_or_else(|| "no answer".into()));
    };
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    v["tag_name"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "the answer has no release tag".into())
}

/// Checks rosfix itself and the programs some of its commands need. `probe` runs a program
/// (replaced in tests); `latest` is the newest published release, if it was looked up.
pub fn tools(
    probe: &dyn Fn(&str, &[&str]) -> Probe,
    latest: Option<Result<String, String>>,
) -> Vec<Check> {
    let mut out = Vec::new();
    let version = env!("CARGO_PKG_VERSION");

    // ---- rosfix
    let v = match &latest {
        None => check(Level::Ok, "rosfix", version)
            .help("`rosfix doctor --online` also checks for a newer release."),
        Some(Ok(l)) => match newer_release(version, l) {
            Some(n) => check(
                Level::Warning,
                "rosfix",
                format!("{version}: version {n} is available"),
            )
            .help("Update: `cargo install rosfix` or `pip install -U rosfix`."),
            None if newer_release(l, version).is_some() => check(
                Level::Ok,
                "rosfix",
                format!("{version} (newer than the latest release, {l})"),
            ),
            None => check(
                Level::Ok,
                "rosfix",
                format!("{version} (the latest release)"),
            ),
        },
        Some(Err(e)) => check(Level::Ok, "rosfix", version)
            .help(format!("Could not check for a newer release: {e}")),
    };
    out.push(v.in_group("rosfix"));

    let embedded: Vec<&str> = ["humble", "jazzy", "kilted"]
        .into_iter()
        .filter(|d| crate::pack::embedded(d).is_some())
        .collect();
    let local: usize = ["humble", "jazzy", "kilted", "rolling"]
        .into_iter()
        .filter_map(crate::pack::local_dir)
        .filter_map(|d| std::fs::read_dir(d).ok())
        .map(|rd| rd.flatten().count())
        .sum();
    let packs = format!(
        "{} built in{}",
        embedded.join(", "),
        match local {
            0 => String::new(),
            n => format!("; {n} local pack file(s) from --online"),
        }
    );
    out.push(
        check(
            if embedded.len() == 3 {
                Level::Ok
            } else {
                Level::Error
            },
            "knowledge packs",
            packs,
        )
        .in_group("rosfix"),
    );

    use crate::assist::registry::{Installed, installed_in, model_dir};
    let mut tiers = Vec::new();
    let mut model = check(Level::Ok, "fix model", "");
    if let Some(dir) = model_dir() {
        for t in rosfix_model::Tier::ALL {
            match installed_in(&dir, t) {
                Installed::Missing => {}
                Installed::Released { .. } => tiers.push(t.name().to_string()),
                Installed::Other { .. } => tiers.push(format!("{} (not the release)", t.name())),
                Installed::Damaged(e) => {
                    model = model.help(format!(
                        "{}.rfm is damaged ({e}); reinstall it with `rosfix model pull {}`.",
                        t.name(),
                        t.name()
                    ));
                    model.level = Level::Warning;
                }
            }
        }
    }
    model.message = if tiers.is_empty() {
        "built-in ranker (321 numbers)".into()
    } else {
        format!("built-in ranker; installed: {}", tiers.join(", "))
    };
    out.push(model.in_group("rosfix"));

    // ---- tools
    let docker = probe("docker", &["version", "--format", "{{.Server.Version}}"]);
    let docker_ok = matches!(docker, Probe::Ran(_));
    out.push(
        match docker {
            Probe::Ran(v) => check(Level::Ok, "docker", format!("Docker {v}")),
            Probe::Failed(e) => check(
                Level::Warning,
                "docker",
                format!("installed, but the Docker daemon does not answer: {e}"),
            )
            .help("Start Docker Desktop, or `sudo service docker start`; `rosfix confirm` and `fix --verify-build` need it."),
            Probe::Missing => check(
                Level::Warning,
                "docker",
                "not found: `rosfix confirm` and `fix --verify-build` need it",
            )
            .help(install_hint("docker")),
        }
        .in_group("tools"),
    );

    out.push(
        match probe("colcon", &["--help"]) {
            Probe::Ran(_) => check(Level::Ok, "colcon", "found"),
            Probe::Failed(e) => check(
                Level::Warning,
                "colcon",
                format!("found, but it fails: {e}"),
            ),
            Probe::Missing if docker_ok => check(
                Level::Note,
                "colcon",
                "not found: `fix --verify-build` builds in Docker instead",
            ),
            Probe::Missing => check(
                Level::Warning,
                "colcon",
                "not found: `fix --verify-build` needs colcon or Docker",
            )
            .help(install_hint("colcon")),
        }
        .in_group("tools"),
    );

    out.push(
        match probe("rosdep", &["--version"]) {
            Probe::Ran(v) => check(Level::Ok, "rosdep", v),
            Probe::Failed(e) => {
                check(Level::Warning, "rosdep", format!("found, but it fails: {e}"))
            }
            Probe::Missing => check(
                Level::Note,
                "rosdep",
                "not found: needed to install a workspace's dependencies (`confirm --deps` uses the container's)",
            )
            .help(install_hint("rosdep")),
        }
        .in_group("tools"),
    );
    out
}

const PACK_DISTROS: &[&str] = &["humble", "jazzy", "kilted", "rolling"];
const DISCOVERY_RANGES: &[&str] = &["SUBNET", "LOCALHOST", "OFF", "SYSTEM_DEFAULT"];

/// Where rmw_zenoh_cpp's default session configuration looks for the Zenoh router.
const ZENOH_ROUTER_ADDR: &str = "127.0.0.1:7447";

/// True if something accepts TCP connections at `addr` (within a short timeout).
fn tcp_open(addr: &str) -> bool {
    addr.parse::<std::net::SocketAddr>().is_ok_and(|a| {
        std::net::TcpStream::connect_timeout(&a, std::time::Duration::from_millis(300)).is_ok()
    })
}

/// Runs every check against an environment (variable name → value).
pub fn run(env: &BTreeMap<String, String>) -> Vec<Check> {
    run_with(env, &tcp_open)
}

/// `run`, with the probe that tells whether a TCP port is open (replaced in tests).
fn run_with(env: &BTreeMap<String, String>, port_open: &dyn Fn(&str) -> bool) -> Vec<Check> {
    let get = |k: &str| env.get(k).map(|v| v.trim()).filter(|v| !v.is_empty());
    let mut out = Vec::new();

    // ---- distribution
    let distro = get("ROS_DISTRO");
    match distro {
        None => out.push(
            check(
                Level::Warning,
                "ROS_DISTRO",
                "not set: no ROS 2 environment is sourced in this shell",
            )
            .help("Source /opt/ros/<distro>/setup.bash (and your workspace's install/setup.bash)."),
        ),
        Some(d) if PACK_DISTROS.contains(&d) => {
            out.push(check(Level::Ok, "ROS_DISTRO", d));
        }
        Some(d) => out.push(check(
            Level::Note,
            "ROS_DISTRO",
            format!("`{d}`: rosfix has no knowledge pack for it (packs: humble, jazzy, kilted)"),
        )),
    }
    let newer = matches!(distro, Some("jazzy" | "kilted" | "rolling"));

    // ---- install prefixes
    let prefixes: Vec<&str> = get("AMENT_PREFIX_PATH")
        .map(|v| {
            v.split(if cfg!(windows) { ';' } else { ':' })
                .filter(|p| !p.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if prefixes.is_empty() {
        out.push(check(
            Level::Warning,
            "AMENT_PREFIX_PATH",
            "not set: installed packages cannot be found",
        ));
    } else {
        let missing: Vec<&str> = prefixes
            .iter()
            .copied()
            .filter(|p| !Path::new(p).is_dir())
            .collect();
        for p in &missing {
            out.push(
                check(Level::Warning, "AMENT_PREFIX_PATH", format!("`{p}` does not exist"))
                    .help("A workspace was deleted or moved after it was sourced; open a new shell and source again."),
            );
        }
        if missing.is_empty() {
            out.push(check(
                Level::Ok,
                "AMENT_PREFIX_PATH",
                format!("{} prefix(es)", prefixes.len()),
            ));
        }
    }
    let installed = |pkg: &str| {
        prefixes.iter().any(|p| {
            Path::new(p)
                .join("share/ament_index/resource_index/packages")
                .join(pkg)
                .exists()
        })
    };

    // ---- middleware
    let rmw = get("RMW_IMPLEMENTATION");
    match rmw {
        None => out.push(check(
            Level::Ok,
            "RMW_IMPLEMENTATION",
            "not set (the distribution's default middleware)",
        )),
        Some(v) if KNOWN_RMW.contains(&v) => {
            if !prefixes.is_empty() && !installed(v) {
                out.push(
                    check(
                        Level::Error,
                        "RMW_IMPLEMENTATION",
                        format!("`{v}` is not installed in any prefix; nodes abort at startup"),
                    )
                    .help(format!(
                        "Install it (e.g. ros-<distro>-{}) or unset the variable.",
                        v.replace('_', "-")
                    )),
                );
            } else {
                out.push(check(Level::Ok, "RMW_IMPLEMENTATION", v));
            }
        }
        Some(v) => match closest(v, KNOWN_RMW.iter().copied()) {
            Some(c) => out.push(
                check(
                    Level::Error,
                    "RMW_IMPLEMENTATION",
                    format!("`{v}` is not a middleware; nodes abort at startup"),
                )
                .help(format!("Did you mean `{c}`?")),
            ),
            None => out.push(check(
                Level::Note,
                "RMW_IMPLEMENTATION",
                format!("`{v}` is not a middleware rosfix knows"),
            )),
        },
    }
    // Which middleware actually runs: the variable, else Fast DDS (the default of every
    // distribution rosfix knows).
    let effective = match (rmw, distro) {
        (Some(v), _) => Some(v),
        (None, Some(d)) if PACK_DISTROS.contains(&d) => Some("rmw_fastrtps_cpp"),
        _ => None,
    };

    // ---- domain
    if let Some(v) = get("ROS_DOMAIN_ID") {
        if !domain_id_valid(v) {
            out.push(check(
                Level::Error,
                "ROS_DOMAIN_ID",
                format!("`{v}` is not a domain ID (an integer from 0 to 232); participants fail to start"),
            ));
        } else if let Ok(102..=214) = v.parse::<u32>() {
            out.push(
                check(
                    Level::Note,
                    "ROS_DOMAIN_ID",
                    format!("`{v}` can collide with ephemeral ports on Linux"),
                )
                .help("Use 0-101 or 215-232."),
            );
        } else {
            out.push(check(Level::Ok, "ROS_DOMAIN_ID", v));
        }
    }

    // ---- discovery
    let range = get("ROS_AUTOMATIC_DISCOVERY_RANGE");
    if let Some(v) = get("ROS_LOCALHOST_ONLY") {
        if v != "0" && v != "1" {
            out.push(check(
                Level::Warning,
                "ROS_LOCALHOST_ONLY",
                format!("`{v}` is neither 0 nor 1"),
            ));
        }
        if newer {
            let c = check(
                Level::Warning,
                "ROS_LOCALHOST_ONLY",
                "deprecated since Jazzy",
            );
            out.push(if range.is_some() {
                c.help("ROS_AUTOMATIC_DISCOVERY_RANGE is also set and the two can disagree; unset ROS_LOCALHOST_ONLY.")
            } else {
                c.help("Use ROS_AUTOMATIC_DISCOVERY_RANGE=LOCALHOST instead.")
            });
        }
    }
    if let Some(v) = range {
        if !DISCOVERY_RANGES.contains(&v) {
            out.push(check(
                Level::Error,
                "ROS_AUTOMATIC_DISCOVERY_RANGE",
                format!("`{v}` is not one of SUBNET, LOCALHOST, OFF, SYSTEM_DEFAULT"),
            ));
        } else if distro == Some("humble") {
            out.push(check(
                Level::Note,
                "ROS_AUTOMATIC_DISCOVERY_RANGE",
                "has no effect on Humble (added in Iron)",
            ));
        } else {
            out.push(check(Level::Ok, "ROS_AUTOMATIC_DISCOVERY_RANGE", v));
        }
    }

    // ---- DDS configuration files
    for var in crate::agents::network::DDS_FILE_VARS {
        let Some(v) = get(var) else { continue };
        let for_cyclone = *var == "CYCLONEDDS_URI";
        if let Some(e) = effective {
            let is_cyclone = e.starts_with("rmw_cyclonedds");
            let is_fast = e.starts_with("rmw_fastrtps");
            if (for_cyclone && is_fast) || (!for_cyclone && is_cyclone) {
                out.push(check(
                    Level::Warning,
                    var,
                    format!("is set, but the middleware is `{e}`, which ignores it"),
                ));
            }
        }
        let mut any = false;
        for path in dds_config_paths(v) {
            any = true;
            match std::fs::read_to_string(path) {
                Err(_) => out.push(check(
                    Level::Error,
                    var,
                    format!("`{path}` does not exist or cannot be read"),
                )),
                Ok(text) => match roxmltree::Document::parse(&text) {
                    Err(e) => out.push(check(
                        Level::Error,
                        var,
                        format!("`{path}` is not valid XML: {e}"),
                    )),
                    Ok(doc) => {
                        if !for_cyclone && fastdds_shm_only(&doc) {
                            out.push(
                                check(Level::Warning, var, format!("`{path}` allows only shared-memory transport"))
                                    .help("Nodes on other machines or in containers without a shared /dev/shm will not connect. Add a UDPv4 transport."),
                            );
                        } else {
                            out.push(check(Level::Ok, var, path));
                        }
                    }
                },
            }
        }
        if !any {
            out.push(check(Level::Ok, var, "inline XML"));
        }
    }

    // ---- Zenoh (rmw_zenoh_cpp)
    let zenoh = effective == Some("rmw_zenoh_cpp");
    for var in ZENOH_FILE_VARS.iter().chain(ZENOH_VALUE_VARS) {
        let Some(v) = get(var) else { continue };
        if effective.is_some() && !zenoh {
            out.push(check(
                Level::Warning,
                var,
                format!(
                    "is set, but the middleware is `{}`, which ignores it",
                    effective.unwrap_or("")
                ),
            ));
        }
        if ZENOH_FILE_VARS.contains(var) {
            let path = v.trim_start_matches("file://");
            if Path::new(path).is_file() {
                out.push(check(Level::Ok, var, path));
            } else {
                out.push(check(
                    Level::Error,
                    var,
                    format!("`{path}` does not exist or is not a file; rmw_zenoh_cpp fails to initialize (\"Invalid configuration file\")"),
                ));
            }
        } else if let Some(m) = zenoh_value_problem(var, v) {
            out.push(check(Level::Warning, var, m));
        } else {
            out.push(check(Level::Ok, var, v));
        }
    }
    // With the default session configuration every process connects to a router on
    // localhost:7447; without one, nodes start but never discover each other.
    let custom_connect = get("ZENOH_SESSION_CONFIG_URI").is_some()
        || get("ZENOH_CONFIG_OVERRIDE")
            .is_some_and(|o| o.contains("connect") || o.contains("mode"));
    let skip_check =
        get("ZENOH_ROUTER_CHECK_ATTEMPTS").is_some_and(|v| v.trim_start().starts_with('-'));
    if zenoh && !custom_connect && !skip_check {
        if port_open(ZENOH_ROUTER_ADDR) {
            out.push(check(
                Level::Ok,
                "Zenoh router",
                format!("listening on {ZENOH_ROUTER_ADDR}"),
            ));
        } else {
            out.push(
                check(
                    Level::Warning,
                    "Zenoh router",
                    format!("nothing listens on {ZENOH_ROUTER_ADDR}; nodes using rmw_zenoh_cpp start but do not discover each other"),
                )
                .help("Start a router first: `ros2 run rmw_zenoh_cpp rmw_zenohd`."),
            );
        }
    }
    out
}

/// A Fast DDS profile whose participants can only use shared memory: built-in transports
/// disabled with only SHM user transports, or `builtinTransports` set to SHM.
fn fastdds_shm_only(doc: &roxmltree::Document) -> bool {
    let text = |n: roxmltree::Node| n.text().unwrap_or("").trim().to_string();
    let named = |name: &'static str| {
        doc.descendants()
            .filter(move |n| n.tag_name().name() == name)
    };
    if named("builtinTransports").any(|n| text(n).eq_ignore_ascii_case("SHM")) {
        return true;
    }
    let builtin_off = named("useBuiltinTransports").any(|n| text(n).eq_ignore_ascii_case("false"));
    if !builtin_off {
        return false;
    }
    let types: Vec<String> = named("transport_descriptor")
        .filter_map(|d| {
            d.children()
                .find(|c| c.tag_name().name() == "type")
                .map(text)
        })
        .collect();
    !types.is_empty() && types.iter().all(|t| t.eq_ignore_ascii_case("SHM"))
}

/// Plain-text report: one line per check, marked ✓ (ok), • (note), ! (warning) or
/// ✗ (error), under a heading per group.
pub fn text(checks: &[Check]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let mut group = "";
    for c in checks {
        if c.group != group {
            group = c.group;
            let title = match group {
                "rosfix" => "rosfix",
                "tools" => "Tools for `confirm` and `fix --verify-build`",
                _ => "ROS 2 environment of this shell",
            };
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = writeln!(out, "{title}");
        }
        let mark = match c.level {
            Level::Ok => "✓",
            Level::Note => "•",
            Level::Warning => "!",
            Level::Error => "✗",
        };
        let _ = writeln!(out, "  [{mark}] {:<29} {}", c.subject, c.message);
        if let Some(h) = &c.help {
            let _ = writeln!(out, "      {:<29} {}", "", h);
        }
    }
    let n = |l: Level| checks.iter().filter(|c| c.level == l).count();
    let _ = writeln!(
        out,
        "\n{} error(s), {} warning(s), {} note(s)",
        n(Level::Error),
        n(Level::Warning),
        n(Level::Note)
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn levels(c: &[Check], subject: &str) -> Vec<Level> {
        c.iter()
            .filter(|x| x.subject == subject)
            .map(|x| x.level)
            .collect()
    }

    #[test]
    fn newer_release_compares_numerically() {
        assert_eq!(
            newer_release("0.2.10", "v0.2.11").as_deref(),
            Some("0.2.11")
        );
        assert_eq!(newer_release("0.2.10", "v0.3.0").as_deref(), Some("0.3.0"));
        assert_eq!(newer_release("0.2.10", "v0.2.9"), None);
        assert_eq!(newer_release("0.2.10", "0.2.10"), None);
        assert_eq!(newer_release("0.2.10", "nightly"), None);
    }

    fn tool_checks(
        docker: Probe,
        colcon: Probe,
        latest: Option<Result<String, String>>,
    ) -> Vec<Check> {
        let fake = move |p: &str, _: &[&str]| match p {
            "docker" => docker.clone(),
            "colcon" => colcon.clone(),
            _ => Probe::Missing,
        };
        tools(&fake, latest)
    }

    #[test]
    fn tools_report_version_packs_and_programs() {
        let c = tool_checks(Probe::Ran("27.3.1".into()), Probe::Missing, None);
        assert!(c.iter().all(|x| x.level != Level::Error), "{c:#?}");
        assert_eq!(levels(&c, "rosfix"), [Level::Ok]);
        assert_eq!(levels(&c, "knowledge packs"), [Level::Ok]);
        assert_eq!(levels(&c, "docker"), [Level::Ok]);
        // With Docker, colcon is optional.
        assert_eq!(levels(&c, "colcon"), [Level::Note]);
        assert_eq!(levels(&c, "rosdep"), [Level::Note]);
        let t = text(&c);
        assert!(
            t.contains("[✓] docker") && t.contains("Docker 27.3.1"),
            "{t}"
        );
    }

    #[test]
    fn missing_docker_and_colcon_get_install_hints() {
        let c = tool_checks(Probe::Missing, Probe::Missing, None);
        assert_eq!(levels(&c, "docker"), [Level::Warning]);
        assert_eq!(levels(&c, "colcon"), [Level::Warning]);
        assert!(
            c.iter()
                .filter(|x| x.group == "tools")
                .all(|x| x.help.is_some())
        );
        let c = tool_checks(
            Probe::Failed("daemon not running".into()),
            Probe::Missing,
            None,
        );
        assert!(c[3].message.contains("daemon does not answer"), "{c:#?}");
    }

    #[test]
    fn newer_release_is_a_warning() {
        let c = tool_checks(Probe::Missing, Probe::Missing, Some(Ok("v99.0.0".into())));
        assert_eq!(levels(&c, "rosfix"), [Level::Warning]);
        assert!(c[0].message.contains("99.0.0 is available"));
        let c = tool_checks(Probe::Missing, Probe::Missing, Some(Ok("v0.0.1".into())));
        assert_eq!(levels(&c, "rosfix"), [Level::Ok]);
        assert!(
            c[0].message
                .contains("newer than the latest release, v0.0.1")
        );
        let c = tool_checks(Probe::Missing, Probe::Missing, Some(Err("offline".into())));
        assert_eq!(levels(&c, "rosfix"), [Level::Ok]);
    }

    #[test]
    fn empty_environment_warns_once_per_missing_variable() {
        let c = run(&env(&[]));
        assert_eq!(levels(&c, "ROS_DISTRO"), [Level::Warning]);
        assert_eq!(levels(&c, "AMENT_PREFIX_PATH"), [Level::Warning]);
        assert!(c.iter().all(|x| x.level != Level::Error), "{c:#?}");
    }

    #[test]
    fn middleware_and_domain_errors() {
        let c = run(&env(&[
            ("ROS_DISTRO", "jazzy"),
            ("RMW_IMPLEMENTATION", "rmw_cyclonedds_cp"),
            ("ROS_DOMAIN_ID", "300"),
            ("ROS_AUTOMATIC_DISCOVERY_RANGE", "LOCAL"),
        ]));
        assert_eq!(levels(&c, "RMW_IMPLEMENTATION"), [Level::Error]);
        assert!(
            c.iter()
                .any(|x| x.help.as_deref() == Some("Did you mean `rmw_cyclonedds_cpp`?"))
        );
        assert_eq!(levels(&c, "ROS_DOMAIN_ID"), [Level::Error]);
        assert_eq!(levels(&c, "ROS_AUTOMATIC_DISCOVERY_RANGE"), [Level::Error]);
    }

    #[test]
    fn localhost_only_is_deprecated_on_jazzy_not_humble() {
        let j = run(&env(&[
            ("ROS_DISTRO", "jazzy"),
            ("ROS_LOCALHOST_ONLY", "1"),
        ]));
        assert_eq!(levels(&j, "ROS_LOCALHOST_ONLY"), [Level::Warning]);
        let h = run(&env(&[
            ("ROS_DISTRO", "humble"),
            ("ROS_LOCALHOST_ONLY", "1"),
        ]));
        assert!(levels(&h, "ROS_LOCALHOST_ONLY").is_empty());
    }

    #[test]
    fn dds_files_are_read_and_checked() {
        let dir = std::env::temp_dir().join(format!("rosfix-doctor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shm = dir.join("shm.xml");
        std::fs::write(&shm, "<profiles><transport_descriptors><transport_descriptor><transport_id>s</transport_id><type>SHM</type></transport_descriptor></transport_descriptors><participant profile_name=\"p\" is_default_profile=\"true\"><rtps><userTransports><transport_id>s</transport_id></userTransports><useBuiltinTransports>false</useBuiltinTransports></rtps></participant></profiles>").unwrap();
        let bad = dir.join("bad.xml");
        std::fs::write(&bad, "<CycloneDDS><Domain>").unwrap();
        let c = run(&env(&[
            ("ROS_DISTRO", "jazzy"),
            ("FASTRTPS_DEFAULT_PROFILES_FILE", shm.to_str().unwrap()),
            ("CYCLONEDDS_URI", &format!("file://{}", bad.display())),
        ]));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            levels(&c, "FASTRTPS_DEFAULT_PROFILES_FILE"),
            [Level::Warning]
        );
        // Cyclone config under the default (Fast DDS) middleware: ignored, and broken.
        assert_eq!(levels(&c, "CYCLONEDDS_URI"), [Level::Warning, Level::Error]);
        let missing = run(&env(&[(
            "FASTDDS_DEFAULT_PROFILES_FILE",
            "/definitely/not/here.xml",
        )]));
        assert_eq!(
            levels(&missing, "FASTDDS_DEFAULT_PROFILES_FILE"),
            [Level::Error]
        );
    }

    #[test]
    fn zenoh_environment() {
        let base = [
            ("ROS_DISTRO", "jazzy"),
            ("RMW_IMPLEMENTATION", "rmw_zenoh_cpp"),
        ];
        let with = |extra: &[(&str, &str)], open: bool| {
            let mut e = env(&base);
            e.extend(env(extra));
            run_with(&e, &move |_| open)
        };
        let c = with(&[], false);
        assert_eq!(levels(&c, "Zenoh router"), [Level::Warning]);
        assert_eq!(levels(&with(&[], true), "Zenoh router"), [Level::Ok]);
        let c = with(
            &[
                ("ZENOH_SESSION_CONFIG_URI", "/definitely/not/here.json5"),
                ("ZENOH_CONFIG_OVERRIDE", "mode=peer"),
                ("ZENOH_ROUTER_CHECK_ATTEMPTS", "forever"),
                ("ZENOH_SHM_MESSAGE_SIZE_THRESHOLD", "1000"),
            ],
            false,
        );
        assert_eq!(levels(&c, "ZENOH_SESSION_CONFIG_URI"), [Level::Error]);
        assert_eq!(levels(&c, "ZENOH_CONFIG_OVERRIDE"), [Level::Warning]);
        assert_eq!(levels(&c, "ZENOH_ROUTER_CHECK_ATTEMPTS"), [Level::Warning]);
        assert_eq!(
            levels(&c, "ZENOH_SHM_MESSAGE_SIZE_THRESHOLD"),
            [Level::Warning]
        );
        // A custom session configuration may not use a local router.
        assert!(levels(&c, "Zenoh router").is_empty());
        let ok = with(
            &[
                (
                    "ZENOH_CONFIG_OVERRIDE",
                    "scouting/multicast/enabled=true;listen/endpoints=[\"tcp/0.0.0.0:7448\"]",
                ),
                ("ZENOH_SHM_MESSAGE_SIZE_THRESHOLD", "4096"),
            ],
            true,
        );
        assert!(
            ok.iter()
                .filter(|x| x.subject.starts_with("Z"))
                .all(|x| x.level == Level::Ok),
            "{ok:#?}"
        );
        // Zenoh variables under a DDS middleware do nothing.
        let dds = run_with(
            &env(&[
                ("ROS_DISTRO", "jazzy"),
                ("ZENOH_ROUTER_CHECK_ATTEMPTS", "3"),
            ]),
            &|_| false,
        );
        assert_eq!(
            levels(&dds, "ZENOH_ROUTER_CHECK_ATTEMPTS"),
            [Level::Warning, Level::Ok]
        );
    }

    #[test]
    fn healthy_environment_has_no_problems() {
        let dir = std::env::temp_dir();
        let c = run(&env(&[
            ("ROS_DISTRO", "kilted"),
            ("AMENT_PREFIX_PATH", dir.to_str().unwrap()),
            ("ROS_DOMAIN_ID", "42"),
            ("ROS_AUTOMATIC_DISCOVERY_RANGE", "LOCALHOST"),
        ]));
        assert!(c.iter().all(|x| x.level == Level::Ok), "{c:#?}");
    }
}
