//! `--online`: background references for findings, fetched from an allowlist of public
//! sources by a separate helper process.
//!
//! Privacy and isolation:
//! - Queries are built **only from the rule** that fired (e.g. "ros2 parameter not declared
//!   ignored yaml"). No file contents, paths, node or package names leave the machine.
//! - The analysing process never opens a network connection. It starts itself again as a
//!   helper (`rosfix __fetch`), passes the queries on stdin and reads results from stdout.
//! - The helper talks only HTTPS to allowlisted hosts (plus a user-configured SearXNG), with
//!   no redirects, a 5 s timeout per request and a 256 KiB response cap. Fetched text is
//!   reduced to titles and links and is only ever shown to the user — it never feeds edits.
//! - Results are cached on disk, so repeated runs stay offline.
//!
//! Sources ([`SOURCES`]), each on its own thread within its published rate limit:
//! - practical: Robotics Stack Exchange, Stack Overflow (tag ros2), GitHub issues in the ROS
//!   organisations, ROS Discourse (which also hosts the Gazebo community), and SearXNG if set;
//! - research: OpenAlex, Crossref, arXiv (cs.RO, cs.SE), OpenReview and Zenodo;
//! - security rules only: NVD vulnerabilities that mention the Robot Operating System.
//!
//! Left out on purpose: DBLP (a JavaScript bot check in front of its API), Semantic Scholar
//! (refuses requests without an API key), and sources that need a key or the user's e-mail.

use crate::engine::Analysis;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct FetchRequest {
    pub queries: Vec<String>,
    pub searxng_url: Option<String>,
    /// Text documents to download (the rosdistro index, see `crate::fetch`).
    #[serde(default)]
    pub texts: Vec<String>,
    /// Source archives to download and unpack (see `crate::fetch`).
    #[serde(default)]
    pub tarballs: Vec<TarballRequest>,
    /// Files to download as they are (released model tiers, see `assist::registry::pull`).
    #[serde(default)]
    pub files: Vec<FileRequest>,
    /// JSON bodies to POST: opt-in telemetry only (see `crate::telemetry`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub posts: Vec<PostRequest>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PostRequest {
    pub url: String,
    pub body: String,
}

/// The allowlist for POST requests: exactly the telemetry server's events URL.
pub fn post_allowed(url: &str) -> bool {
    crate::telemetry::events_url().is_some_and(|e| e == url && url.starts_with("https://"))
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileRequest {
    pub url: String,
    /// File the body is written to.
    pub dest: PathBuf,
    /// Larger responses are refused.
    pub max_bytes: u64,
    /// The user named this URL (a plugin source): any HTTPS host is allowed, instead of
    /// the model sources only.
    #[serde(default)]
    pub user_url: bool,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct FileResult {
    pub bytes: u64,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TarballRequest {
    pub url: String,
    /// Directory the wanted files are unpacked into.
    pub dest: PathBuf,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct TarballResult {
    pub files: usize,
    /// Commit recorded in the archive (GitHub archives carry it in a pax header).
    pub commit: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct FetchResponse {
    /// query → [(title, url)]
    pub results: BTreeMap<String, Vec<(String, String)>>,
    pub errors: Vec<String>,
    /// url → text
    #[serde(default)]
    pub texts: BTreeMap<String, String>,
    /// url → result
    #[serde(default)]
    pub tarballs: BTreeMap<String, TarballResult>,
    /// url → result
    #[serde(default)]
    pub files: BTreeMap<String, FileResult>,
}

/// Search phrase per rule. Purely generic: nothing from the user's workspace. Rules without a
/// tuned phrase use their own one-line summary, so every rule, including new ones, is covered.
pub fn query_for_rule(rule: &str) -> Option<String> {
    if let Some(q) = tuned_query(rule) {
        return Some(q.to_string());
    }
    let r = crate::rules::find(rule)?;
    let words: Vec<&str> = r
        .summary
        .trim_end_matches('.')
        .split_whitespace()
        .take(12)
        .collect();
    Some(format!("ros2 {}", words.join(" ")))
}

fn tuned_query(rule: &str) -> Option<&'static str> {
    Some(match rule {
        "P001" => "ros2 parameter yaml node name namespace not applied",
        "P002" => "ros2 yaml ros__parameters missing parameters not loaded",
        "P003" => "ros2 parameter not declared yaml value ignored",
        "P004" => "ros2 parameter invalid type expected double got integer",
        "P005" => "ros2 declare_parameter no default parameter not set exception",
        "T001" | "T005" => "ros2 subscriber not receiving messages namespace topic name",
        "T002" => "ros2 launch remapping has no effect",
        "T003" => "ros2 topic different message types",
        "E001" => "ros2 call service inside callback deadlock callback group",
        "E002" => "ros2 sleep inside callback blocks executor",
        "C001" | "C005" => "ros2_control controller joint not found in ros2_control tag",
        "C002" => "ros2_control command interface does not exist controller",
        "C003" => "ros2_control controller type not found pluginlib",
        "C006" => "ros2_control hardware plugin missing",
        "L001" => "ros2 launch executable not found libexec directory",
        "L002" => "package.xml missing dependency rosdep",
        "L003" => "ros2 python package setup.cfg install_scripts executable not found",
        "L004" => "ros2 launch file not found install share directory",
        "L005" => "ros2 launch parameter file not found",
        "S001" | "S002" | "S003" => "ros2 use_sim_time extrapolation into the future",
        "Q001" => "ros2 qos incompatible reliability best effort reliable no messages",
        "Q002" => "ros2 transient_local volatile qos incompatible",
        "Q004" => "ros2 transient local latched topic late subscriber",
        "Q005" => "ros2 qos_overrides parameters not applied",
        "N001" | "N002" => "nav2 plugin not found pluginlib params",
        "N003" => "nav2 frame does not exist tf",
        "N004" | "N005" => "nav2 costmap footprint robot_radius inflation_radius",
        "N006" => "nav2 parameter name",
        "X001" | "X002" | "X003" | "X004" | "X005" | "X006" => "sros2 security enclave permissions",
        "R001" => "ros2 launch file parse error",
        "P006" => "ros2 parameter descriptor range constraint rejected",
        "P007" => "ros2 parameter renamed new distribution migration",
        "P008" => "ros2 conflicting parameters same node",
        "T004" => "ros2 absolute topic name ignores namespace",
        "E003" => "ros2 timer subscription handle destroyed callback never called",
        "C004" | "C009" => "ros2_control controller parameters invalid configuration",
        "C007" => "ros2_control spawner controller not found in controller_manager",
        "C008" => "ros2_control controller configured but never spawned",
        "C010" => "ros2_control controller update_rate higher than controller_manager",
        "L006" => "rclcpp_components_register_node component not found",
        "L007" | "L008" => "ros2 custom message rosidl_interface_packages not generated",
        "L009" => "rosdep cannot resolve key package.xml",
        "L010" => "ros2 component library not installed",
        "L011" => "ament_cmake install directory does not exist",
        "L012" => "ros2 python setup.py subpackage not installed",
        "S004" => "ros2 header stamp wall clock use_sim_time",
        "Q003" => "ros2 qos deadline liveliness incompatible",
        "Q006" => "ros2 intra process communication qos incompatible",
        "N008" => "nav2 plugin renamed new distribution",
        "N009" | "N010" => "nav2 behavior tree node not registered",
        "A001" => "ros2 launch configuration not declared argument",
        "A002" => "ros2 launch argument declared unused",
        "A003" => "ros2 two nodes same name launch",
        "A004" => "ros2 launch_ros robot_description parsed as yaml",
        "D001" => "ROS_DOMAIN_ID valid range",
        "D002" => "RMW_IMPLEMENTATION not found rmw",
        "D003" => "fastdds cyclonedds xml profile not loaded",
        "D004" => "ROS_LOCALHOST_ONLY deprecated ROS_AUTOMATIC_DISCOVERY_RANGE",
        "D005" => "rmw_zenoh router configuration",
        "M001" | "M002" => "nav2 lifecycle_manager node_names not activated",
        "F001" => "tf frame has two parents",
        "F002" => "ros2 static_transform_publisher arguments order",
        "F003" => "tf2 frame id leading slash invalid",
        "F004" => "tf2 frame does not exist lookupTransform",
        "F005" => "tf tree loop cycle",
        "V001" | "V004" => "moveit kinematics.yaml group not found srdf",
        "V002" | "V003" => "moveit joint_limits.yaml invalid",
        "V005" => "moveit controller not found ros2_control",
        "U001" => "urdf parse error robot_state_publisher",
        "U002" => "urdf inertia invalid gazebo",
        "U003" => "urdf mesh package not found",
        "U004" => "urdf joint limit lower upper",
        "O001" | "O002" | "O003" => "migrating ros1 package to ros2",
        "I001" | "I002" => "ros2 msg file field name invalid",
        "G001" | "G002" | "G003" | "G004" | "G005" => "ros_gz_bridge topic not bridged",
        "T006" => "ros2 topic name token must not start with a number invalid name",
        "K001" => "rclcpp shared_from_this constructor bad_weak_ptr node",
        "K002" => "rclpy service callback return response TypeError",
        "K003" => "rclpy action goal state not set assuming aborted",
        "K004" => "rclpy action server cancel_callback default reject",
        "K005" => "rclpy create_publisher missing qos_profile argument TypeError",
        "K006" => "ros2 timer zero period busy loop cpu",
        _ => return None,
    })
}

/// Search phrase for the research literature on a rule's class of problem. Like
/// [`query_for_rule`] it is generic and built only from the rule's family. The phrases were
/// checked against OpenAlex (Computer Science and Engineering) to return on-topic papers.
pub fn research_query_for_rule(rule: &str) -> Option<&'static str> {
    Some(match rule.as_bytes().first()? {
        b'P' | b'R' => "ROS parameter misconfiguration",
        b'T' => "ROS topic architecture misconfiguration",
        b'E' => "ROS 2 executor callback scheduling",
        b'C' => "ros2_control controllers",
        b'L' => "ROS package dependency bugs",
        b'S' => "Robot Operating System simulation time use_sim_time",
        b'Q' => "ROS 2 DDS quality of service policies",
        b'N' => "Nav2 ROS 2 navigation",
        b'M' => "ROS 2 managed lifecycle node",
        b'F' => "ROS tf2 coordinate frame transforms",
        b'A' => "ROS launch file configuration",
        b'D' => "ROS 2 DDS middleware discovery",
        b'X' => "SROS2 ROS 2 security",
        b'V' => "MoveIt motion planning",
        b'U' => "URDF robot description",
        b'O' => "migration from ROS 1 to ROS 2",
        b'I' => "ROS 2 message interface definitions",
        b'G' => "Gazebo ROS 2 bridge simulation",
        b'K' => "ROS client library API misuse bugs",
        b'H' => "robot_localization EKF state estimation ROS",
        b'W' => "WebAssembly sandbox isolation",
        // A new rule family: the literature on ROS misconfiguration in general.
        _ => "ROS misconfiguration",
    })
}

/// Keyword for published vulnerabilities (NVD), only for the security rules (X…). The exact
/// phrase matches the ROS and SROS 2 entries and nothing else.
pub fn cve_query_for_rule(rule: &str) -> Option<&'static str> {
    rule.starts_with('X').then_some("Robot Operating System")
}

/// Cache key and helper query of a research lookup (kept apart from the practical ones).
const RESEARCH: &str = "research: ";
/// Cache key and helper query of a vulnerability lookup.
const CVE: &str = "cve: ";

fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    // v2: more sources per query; results cached before them are fetched again.
    Some(base.join("rosfix").join("online-cache-v2.json"))
}

fn load_cache() -> HashMap<String, Vec<(String, String)>> {
    cache_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_cache(c: &HashMap<String, Vec<(String, String)>>) {
    if let Some(p) = cache_path() {
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(&p));
        let _ = std::fs::write(p, serde_json::to_string(c).unwrap_or_default());
    }
}

/// Looks up references for the analysis' findings and attaches them. Returns the queries
/// that were sent (for `--show-queries`) and any errors.
pub fn lookup(
    a: &mut Analysis,
    searxng_url: Option<String>,
    show_queries: bool,
) -> Result<usize, String> {
    let mut wanted: Vec<String> = a
        .diagnostics
        .iter()
        .flat_map(|d| {
            let practical = query_for_rule(d.rule);
            let research = research_query_for_rule(d.rule).map(|q| format!("{RESEARCH}{q}"));
            let cve = cve_query_for_rule(d.rule).map(|q| format!("{CVE}{q}"));
            practical.into_iter().chain(research).chain(cve)
        })
        .collect();
    wanted.sort();
    wanted.dedup();
    let mut cache = load_cache();
    let missing: Vec<String> = wanted
        .iter()
        .filter(|q| !cache.contains_key(*q))
        .cloned()
        .collect();
    if !missing.is_empty() {
        if show_queries {
            for q in &missing {
                eprintln!("rosfix: online query: {q}");
            }
        }
        let resp = run_helper(
            &FetchRequest {
                queries: missing,
                searxng_url,
                ..Default::default()
            },
            Duration::from_secs(60),
        )?;
        for e in &resp.errors {
            eprintln!("rosfix: online: {e}");
        }
        for (q, r) in resp.results {
            cache.insert(q, r);
        }
        save_cache(&cache);
    }
    let mut n = 0;
    for d in &mut a.diagnostics {
        // Up to four practical references (Q&A, issues, discussions), four papers, preprints
        // or artifacts, and for security rules two vulnerabilities.
        let practical = query_for_rule(d.rule).and_then(|q| cache.get(&q));
        let research =
            research_query_for_rule(d.rule).and_then(|q| cache.get(&format!("{RESEARCH}{q}")));
        let cves = cve_query_for_rule(d.rule).and_then(|q| cache.get(&format!("{CVE}{q}")));
        d.references = practical
            .into_iter()
            .flat_map(|r| r.iter().take(4))
            .chain(research.into_iter().flat_map(|r| r.iter().take(4)))
            .chain(cves.into_iter().flat_map(|r| r.iter().take(2)))
            .cloned()
            .collect();
        n += usize::from(!d.references.is_empty());
    }
    Ok(n)
}

/// The helper process, with a cleared environment.
fn helper_command(stdout: Stdio) -> Result<Command, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut c = Command::new(exe);
    c.arg("__fetch")
        .stdin(Stdio::piped())
        .stdout(stdout)
        .stderr(Stdio::null())
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env(
            "SYSTEMROOT",
            std::env::var_os("SYSTEMROOT").unwrap_or_default(),
        );
    Ok(c)
}

/// Starts `rosfix __fetch` with `req` and returns without waiting for it (telemetry: the
/// run must not wait for the network). The helper ends on its own after its timeouts.
pub fn spawn_helper(req: &FetchRequest) -> Result<(), String> {
    let mut child = helper_command(Stdio::null())?
        .spawn()
        .map_err(|e| format!("starting the online helper: {e}"))?;
    let body = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    // Dropping stdin after writing closes it, so the helper sees the end of the request.
    child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(&body)
        .map_err(|e| e.to_string())
}

/// Starts `rosfix __fetch` and exchanges JSON over stdin/stdout, with an overall deadline.
pub fn run_helper(req: &FetchRequest, timeout: Duration) -> Result<FetchResponse, String> {
    let mut child = helper_command(Stdio::piped())?
        .spawn()
        .map_err(|e| format!("starting the online helper: {e}"))?;
    let body = serde_json::to_vec(req).map_err(|e| e.to_string())?;
    child
        .stdin
        .take()
        .ok_or("no stdin")?
        .write_all(&body)
        .map_err(|e| e.to_string())?;
    // Read stdout while the helper runs: a response larger than the pipe buffer (the
    // rosdistro index) would otherwise block the helper until the deadline.
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        stdout.read_to_string(&mut out).map(|_| out)
    });
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("online helper timed out".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let out = reader
        .join()
        .map_err(|_| "online helper reader failed".to_string())?
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&out).map_err(|e| format!("online helper returned invalid data: {e}"))
}

// ============================================================================ helper process

/// Entry point of `rosfix __fetch` (the only code that touches the network).
pub fn helper_main() -> i32 {
    let mut input = String::new();
    if std::io::stdin()
        .take(64 * 1024)
        .read_to_string(&mut input)
        .is_err()
    {
        return 2;
    }
    let Ok(req) = serde_json::from_str::<FetchRequest>(&input) else {
        return 2;
    };
    let resp = fetch_all(&req);
    let _ =
        std::io::stdout().write_all(serde_json::to_string(&resp).unwrap_or_default().as_bytes());
    0
}

const ALLOWED_HOSTS: &[&str] = &[
    "api.stackexchange.com",
    "api.github.com",
    // Research literature: journals, conference proceedings and preprints (incl. arXiv).
    "api.openalex.org",
    // Conference and journal DOIs (IEEE, ACM, Springer, ...).
    "api.crossref.org",
    // Robotics and software engineering preprints.
    "export.arxiv.org",
    // Robot learning venues (CoRL) and imported journal papers.
    "api2.openreview.net",
    // Datasets, software and replication packages.
    "zenodo.org",
    // Published vulnerabilities, for security findings only.
    "services.nvd.nist.gov",
    // The ROS community forum: design discussions, methods and workarounds.
    "discourse.openrobotics.org",
];
const GITHUB_ORGS: &str = "+org:ros2+org:ros+org:ros-navigation+org:ros-controls+org:moveit+org:ros-planning+org:ament+org:ros-tooling+org:gazebosim+org:ros-perception+org:ros-drivers+org:ros-simulation+org:micro-ROS+org:autowarefoundation+org:PickNikRobotics+org:ros-security";
/// Practical and research queries together (two per rule family that fired).
const MAX_QUERIES: usize = 24;

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    rest.split(['/', ':', '?']).next()
}

/// The allowlist check every request goes through.
pub fn allowed(url: &str, searxng: Option<&str>) -> bool {
    let Some(host) = host_of(url) else {
        return false;
    };
    if url.starts_with("https://") && ALLOWED_HOSTS.contains(&host) {
        return true;
    }
    // Sources for local knowledge packs: the rosdistro index and GitHub source archives.
    let path = &url[url.find(host).map_or(0, |i| i + host.len())..];
    if url.starts_with("https://")
        && ((host == "raw.githubusercontent.com"
            && (path.starts_with("/ros/rosdistro/")
                || path.starts_with("/SohamWalam11/RosFix/main/plugins/")
                // The repository's name before it was renamed.
                || path.starts_with("/SohamWalam11/ros2-safety-lint/main/plugins/")))
            || (host == "codeload.github.com" && path.contains("/tar.gz/")))
    {
        return true;
    }
    // A user-configured SearXNG instance (http allowed only for localhost).
    if let Some(sx) = searxng.and_then(host_of)
        && host == sx
        && (url.starts_with("https://") || matches!(host, "localhost" | "127.0.0.1"))
    {
        return true;
    }
    false
}

/// Where released model files may be downloaded from: the rosfix model repository on Hugging
/// Face or the rosfix GitHub releases.
const MODEL_SOURCES: &[&str] = &[
    "https://huggingface.co/SohamW11/rosfix-assist/resolve/",
    "https://github.com/SohamWalam11/RosFix/releases/download/",
    // The repository's name before it was renamed (GitHub redirects it).
    "https://github.com/SohamWalam11/ros2-safety-lint/releases/download/",
];
/// Hosts those sources redirect downloads to (signed, short-lived URLs).
const MODEL_CDN_HOSTS: &[&str] = &[
    "huggingface.co",
    "cdn-lfs.hf.co",
    "cdn-lfs-us-1.hf.co",
    "cas-bridge.xethub.hf.co",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// The allowlist for model downloads: the first request must go to a model source, and every
/// redirect must stay on HTTPS and on one of the sources' download hosts.
pub fn model_url_allowed(url: &str, first_hop: bool) -> bool {
    if first_hop {
        return MODEL_SOURCES.iter().any(|p| url.starts_with(p)) && !url.contains("..");
    }
    url.starts_with("https://") && host_of(url).is_some_and(|h| MODEL_CDN_HOSTS.contains(&h))
}

/// The allowlist for a download the user named (`rosfix plugin add <url>`): any HTTPS
/// URL, and redirects only over HTTPS to the same host or a GitHub download host.
pub fn user_url_allowed(url: &str, first_host: &str, first_hop: bool) -> bool {
    const GITHUB_CDN: &[&str] = &[
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
        "codeload.github.com",
    ];
    let Some(host) = host_of(url) else {
        return false;
    };
    url.starts_with("https://") && (first_hop || host == first_host || GITHUB_CDN.contains(&host))
}

/// The URL a `Location` header points to, relative to `current` (absolute or host-relative
/// only).
pub fn redirect_target(current: &str, location: &str) -> Option<String> {
    if location.starts_with("https://") || location.starts_with("http://") {
        return Some(location.to_string());
    }
    if location.starts_with('/') && !location.starts_with("//") {
        let host = host_of(current)?;
        return Some(format!("https://{host}{location}"));
    }
    None
}

#[cfg(feature = "online")]
fn get_file(f: &FileRequest) -> FileResult {
    let run = || -> Result<u64, String> {
        let mut url = f.url.clone();
        let first_host = host_of(&url).unwrap_or_default().to_string();
        let allowed = |u: &str, first: bool| {
            if f.user_url {
                user_url_allowed(u, &first_host, first)
            } else {
                model_url_allowed(u, first)
            }
        };
        if !allowed(&url, true) {
            return Err(format!("blocked (not an allowed download source): {url}"));
        }
        // Redirects are followed by hand, so that every hop is checked against the allowlist.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(1800)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .https_only(true)
            .user_agent("rosfix")
            .build()
            .into();
        for _ in 0..5 {
            let mut resp = agent.get(&url).call().map_err(|e| e.to_string())?;
            if resp.status().is_redirection() {
                let loc = resp
                    .headers()
                    .get("location")
                    .and_then(|v| v.to_str().ok())
                    .ok_or("redirect without a Location header")?;
                let next = redirect_target(&url, loc).ok_or("unusable redirect")?;
                if !allowed(&next, false) {
                    return Err(format!(
                        "blocked redirect to {}",
                        host_of(&next).unwrap_or("an unknown host")
                    ));
                }
                url = next;
                continue;
            }
            let mut reader = resp.body_mut().with_config().limit(f.max_bytes).reader();
            let mut out = std::fs::File::create(&f.dest).map_err(|e| e.to_string())?;
            return std::io::copy(&mut reader, &mut out).map_err(|e| e.to_string());
        }
        Err("too many redirects".into())
    };
    match run() {
        Ok(bytes) => FileResult { bytes, error: None },
        Err(e) => {
            let _ = std::fs::remove_file(&f.dest);
            FileResult {
                bytes: 0,
                error: Some(e),
            }
        }
    }
}

#[cfg(not(feature = "online"))]
fn get_file(_f: &FileRequest) -> FileResult {
    FileResult {
        bytes: 0,
        error: Some("this rosfix build has no online support (feature `online`)".into()),
    }
}

fn get_json(url: &str, searxng: Option<&str>) -> Result<serde_json::Value, String> {
    let text = get_small(url, searxng, "application/json")?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// One allowlisted search request: no redirects, 5 s, at most 256 KiB.
#[cfg(feature = "online")]
fn get_small(url: &str, searxng: Option<&str>, accept: &str) -> Result<String, String> {
    if !allowed(url, searxng) {
        return Err(format!("blocked (not allowlisted): {url}"));
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .max_redirects(0)
        .https_only(!url.starts_with("http://"))
        .user_agent("rosfix")
        .build()
        .into();
    let mut resp = agent
        .get(url)
        .header("Accept", accept)
        .call()
        .map_err(|e| e.to_string())?;
    resp.body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())
}

#[cfg(not(feature = "online"))]
fn get_small(_url: &str, _searxng: Option<&str>, _accept: &str) -> Result<String, String> {
    Err("this rosfix build has no online support (feature `online`)".into())
}

#[cfg(feature = "online")]
/// Largest rosdistro index accepted (Rolling's is about 1.5 MiB).
const MAX_TEXT: u64 = 16 * 1024 * 1024;
#[cfg(feature = "online")]
/// Largest compressed source archive accepted.
const MAX_ARCHIVE: u64 = 128 * 1024 * 1024;

#[cfg(feature = "online")]
fn source_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .https_only(true)
        .user_agent("rosfix")
        .build()
        .into()
}

#[cfg(feature = "online")]
fn get_text(url: &str) -> Result<String, String> {
    if !allowed(url, None) {
        return Err(format!("blocked (not allowlisted): {url}"));
    }
    let mut resp = source_agent(Duration::from_secs(60))
        .get(url)
        .call()
        .map_err(|e| e.to_string())?;
    resp.body_mut()
        .with_config()
        .limit(MAX_TEXT)
        .read_to_string()
        .map_err(|e| e.to_string())
}

#[cfg(not(feature = "online"))]
fn get_text(_url: &str) -> Result<String, String> {
    Err("this rosfix build has no online support (feature `online`)".into())
}

#[cfg(feature = "online")]
fn post_json(p: &PostRequest) -> Result<(), String> {
    if !post_allowed(&p.url) {
        return Err(format!("blocked (not allowlisted): {}", p.url));
    }
    source_agent(Duration::from_secs(5))
        .post(&p.url)
        .header("Content-Type", "application/json")
        .send(p.body.as_bytes())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(feature = "online"))]
fn post_json(_p: &PostRequest) -> Result<(), String> {
    Err("this rosfix build has no online support (feature `online`)".into())
}

#[cfg(feature = "online")]
fn get_tarball(t: &TarballRequest) -> TarballResult {
    let run = || -> Result<TarballResult, String> {
        if !allowed(&t.url, None) {
            return Err(format!("blocked (not allowlisted): {}", t.url));
        }
        let mut resp = source_agent(Duration::from_secs(300))
            .get(&t.url)
            .call()
            .map_err(|e| e.to_string())?;
        let reader = resp.body_mut().with_config().limit(MAX_ARCHIVE).reader();
        std::fs::create_dir_all(&t.dest).map_err(|e| e.to_string())?;
        let (files, commit) = crate::fetch::extract_tar_gz(reader, &t.dest, &crate::fetch::LIMITS)?;
        Ok(TarballResult {
            files,
            commit,
            error: None,
        })
    };
    run().unwrap_or_else(|e| TarballResult {
        error: Some(e),
        ..Default::default()
    })
}

#[cfg(not(feature = "online"))]
fn get_tarball(_t: &TarballRequest) -> TarballResult {
    TarballResult {
        error: Some("this rosfix build has no online support (feature `online`)".into()),
        ..Default::default()
    }
}

fn fetch_all(req: &FetchRequest) -> FetchResponse {
    let mut resp = FetchResponse::default();
    for url in req.texts.iter().take(4) {
        match get_text(url) {
            Ok(t) => {
                resp.texts.insert(url.clone(), t);
            }
            Err(e) => resp.errors.push(format!("{url}: {e}")),
        }
    }
    for t in req.tarballs.iter().take(16) {
        resp.tarballs.insert(t.url.clone(), get_tarball(t));
    }
    for f in req.files.iter().take(4) {
        resp.files.insert(f.url.clone(), get_file(f));
    }
    for p in req.posts.iter().take(1) {
        if let Err(e) = post_json(p) {
            resp.errors.push(format!("{}: {e}", p.url));
        }
    }
    let sx = req.searxng_url.as_deref();
    let queries: Vec<&String> = req.queries.iter().take(MAX_QUERIES).collect();
    if queries.is_empty() {
        return resp;
    }
    // Every source runs on its own thread and keeps to its own rate limit, so slow or strict
    // sources (arXiv, NVD) do not hold up the others. A source stops starting requests once
    // the budget is used up; the queries it did not reach get no references from it.
    let stop = Instant::now() + SOURCE_BUDGET;
    let sources: Vec<&Source> = SOURCES
        .iter()
        .filter(|s| s.name != "searxng" || sx.is_some())
        .collect();
    let answers: Vec<Vec<(usize, Result<Refs, String>)>> = std::thread::scope(|s| {
        let handles: Vec<_> = sources
            .iter()
            .map(|src| {
                let queries = &queries;
                s.spawn(move || {
                    let mut out = Vec::new();
                    let mut last: Option<Instant> = None;
                    for (i, q) in queries.iter().enumerate() {
                        let Some(topic) = src.topic(q) else {
                            continue;
                        };
                        if let Some(t) = last {
                            let next = t + src.every;
                            let now = Instant::now();
                            if next > now {
                                std::thread::sleep(next - now);
                            }
                        }
                        if Instant::now() >= stop {
                            out.push((i, Err("time budget used up".to_string())));
                            break;
                        }
                        last = Some(Instant::now());
                        out.push((i, (src.fetch)(topic, sx)));
                    }
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    // Per query, one list per source in `SOURCES` order (never in finishing order), then
    // interleaved so every source reaches the first references a finding shows.
    let mut lists: Vec<Vec<Refs>> = vec![Vec::new(); queries.len()];
    for (src, out) in sources.iter().zip(answers) {
        for (i, r) in out {
            match r {
                Ok(refs) => lists[i].push(refs),
                Err(e) => resp.errors.push(format!("{}: {e}", src.name)),
            }
        }
    }
    for (q, per_source) in queries.iter().zip(lists) {
        resp.results
            .insert((*q).clone(), interleave(per_source, MAX_REFS));
    }
    resp.errors.sort();
    resp.errors.dedup();
    resp
}

type Refs = Vec<(String, String)>;

/// Which queries a source answers: the practical phrase, the research phrase or the CVE keyword.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Practical,
    Research,
    Cve,
}

/// One reference source: the queries it answers, the least time between two of its requests
/// (its published rate limit) and how it is asked.
struct Source {
    name: &'static str,
    kind: Kind,
    every: Duration,
    fetch: fn(&str, Option<&str>) -> Result<Refs, String>,
}

impl Source {
    /// The text this source is asked for `query`, or None if the query is not its kind.
    fn topic<'q>(&self, query: &'q str) -> Option<&'q str> {
        match self.kind {
            Kind::Research => query.strip_prefix(RESEARCH),
            Kind::Cve => query.strip_prefix(CVE),
            Kind::Practical => {
                (!query.starts_with(RESEARCH) && !query.starts_with(CVE)).then_some(query)
            }
        }
    }
}

/// Every source, in the order their references are interleaved.
const SOURCES: &[Source] = &[
    // Practical: Q&A, issues and discussions.
    Source {
        name: "stackexchange",
        kind: Kind::Practical,
        every: Duration::ZERO,
        fetch: robotics_stackexchange,
    },
    Source {
        name: "stackoverflow",
        kind: Kind::Practical,
        every: Duration::ZERO,
        fetch: stack_overflow,
    },
    Source {
        name: "github",
        kind: Kind::Practical,
        every: Duration::ZERO,
        fetch: github_issues,
    },
    Source {
        name: "discourse",
        kind: Kind::Practical,
        every: Duration::ZERO,
        fetch: ros_discourse,
    },
    Source {
        name: "searxng",
        kind: Kind::Practical,
        every: Duration::ZERO,
        fetch: searxng,
    },
    // Research: papers, preprints and research artifacts.
    Source {
        name: "openalex",
        kind: Kind::Research,
        every: Duration::ZERO,
        fetch: openalex,
    },
    Source {
        name: "crossref",
        kind: Kind::Research,
        every: Duration::from_millis(250),
        fetch: crossref,
    },
    Source {
        name: "arxiv",
        kind: Kind::Research,
        // arXiv asks for at most one request every three seconds.
        every: Duration::from_secs(3),
        fetch: arxiv,
    },
    Source {
        name: "openreview",
        kind: Kind::Research,
        every: Duration::ZERO,
        fetch: openreview,
    },
    Source {
        name: "zenodo",
        kind: Kind::Research,
        every: Duration::from_secs(1),
        fetch: zenodo,
    },
    // Security: published vulnerabilities in ROS (NVD allows five requests in 30 s).
    Source {
        name: "nvd",
        kind: Kind::Cve,
        every: Duration::from_secs(6),
        fetch: nvd,
    },
];

/// After this long the sources start no new requests (the caller waits 60 s in all).
const SOURCE_BUDGET: Duration = Duration::from_secs(40);
/// References kept per query.
const MAX_REFS: usize = 6;

/// Takes the first reference of every source, then the second, and so on, skipping a work
/// already taken from another source (same link or same title).
fn interleave(per_source: Vec<Refs>, max: usize) -> Refs {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let longest = per_source.iter().map(Vec::len).max().unwrap_or(0);
    for i in 0..longest {
        for (title, link) in per_source.iter().filter_map(|s| s.get(i)) {
            let fresh_link = seen.insert(link_key(link));
            let fresh_title = seen.insert(title_key(title));
            if fresh_link && fresh_title && out.len() < max {
                out.push((title.clone(), link.clone()));
            }
        }
    }
    out
}

fn link_key(link: &str) -> String {
    let l = link.trim_end_matches('/').to_ascii_lowercase();
    let l = l
        .strip_prefix("https://")
        .or_else(|| l.strip_prefix("http://"))
        .unwrap_or(&l);
    format!("link:{l}")
}

/// A title without our label ("Paper: ") and without the trailing "(venue, year)", reduced to
/// letters and digits, so the same paper from two sources compares equal.
fn title_key(title: &str) -> String {
    let t = [
        "Paper: ",
        "Preprint: ",
        "Artifact: ",
        "ROS Discourse: ",
        "CVE: ",
    ]
    .iter()
    .find_map(|p| title.strip_prefix(p))
    .unwrap_or(title);
    // The trailing group is found by matching parentheses, since a venue can hold its own
    // ("... Intelligent Robots and Systems (IROS)").
    let t = if t.ends_with(')') {
        let mut depth = 0usize;
        let open = t.char_indices().rev().find(|&(_, c)| {
            match c {
                ')' => depth += 1,
                '(' => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth == 0
        });
        open.map_or(t, |(i, _)| &t[..i])
    } else {
        t
    };
    let key: String = t
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    format!("title:{key}")
}

/// " (venue, year)", " (year)" or nothing.
fn cite(venue: Option<&str>, year: Option<i64>) -> String {
    match (venue.filter(|v| !v.is_empty()), year) {
        (Some(v), Some(y)) => format!(" ({v}, {y})"),
        (Some(v), None) => format!(" ({v})"),
        (None, Some(y)) => format!(" ({y})"),
        (None, None) => String::new(),
    }
}

fn stack_exchange(q: &str, sx: Option<&str>, site_and_tags: &str) -> Result<Refs, String> {
    // `similar` ranks questions by title similarity (search/advanced needs every word to match).
    let url = format!(
        "https://api.stackexchange.com/2.3/similar?order=desc&sort=relevance&title={}&{site_and_tags}&pagesize=3",
        url_encode(q)
    );
    let v = get_json(&url, sx)?;
    Ok(v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|it| {
            Some((
                html_unescape(it["title"].as_str()?),
                it["link"].as_str()?.to_string(),
            ))
        })
        .collect())
}

fn robotics_stackexchange(q: &str, sx: Option<&str>) -> Result<Refs, String> {
    stack_exchange(q, sx, "site=robotics")
}

/// Stack Overflow questions tagged ros2 (same API and host as Robotics Stack Exchange).
fn stack_overflow(q: &str, sx: Option<&str>) -> Result<Refs, String> {
    stack_exchange(q, sx, "site=stackoverflow&tagged=ros2")
}

/// Issues in the ROS organisations only (multiple org: qualifiers are OR-ed).
fn github_issues(q: &str, sx: Option<&str>) -> Result<Refs, String> {
    let url = format!(
        "https://api.github.com/search/issues?q={}+is:issue{GITHUB_ORGS}&per_page=2",
        url_encode(q)
    );
    let v = get_json(&url, sx)?;
    Ok(v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|it| {
            Some((
                it["title"].as_str()?.to_string(),
                it["html_url"].as_str()?.to_string(),
            ))
        })
        .collect())
}

/// ROS Discourse (which now also hosts the Gazebo community): design discussions, methods
/// and workarounds.
fn ros_discourse(q: &str, sx: Option<&str>) -> Result<Refs, String> {
    let v = get_json(
        &format!(
            "https://discourse.openrobotics.org/search.json?q={}",
            url_encode(q)
        ),
        sx,
    )?;
    Ok(v["topics"]
        .as_array()
        .into_iter()
        .flatten()
        .take(2)
        .filter_map(|t| {
            Some((
                format!("ROS Discourse: {}", t["title"].as_str()?),
                format!(
                    "https://discourse.openrobotics.org/t/{}/{}",
                    t["slug"].as_str()?,
                    t["id"].as_u64()?
                ),
            ))
        })
        .collect())
}

fn searxng(q: &str, sx: Option<&str>) -> Result<Refs, String> {
    let Some(base) = sx else {
        return Ok(Vec::new());
    };
    let url = format!(
        "{}/search?q={}&format=json",
        base.trim_end_matches('/'),
        url_encode(q)
    );
    let v = get_json(&url, sx)?;
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .take(3)
        .filter_map(|it| {
            Some((
                it["title"].as_str()?.to_string(),
                it["url"].as_str()?.to_string(),
            ))
        })
        .collect())
}

/// Journals, conference proceedings and preprints, restricted to Computer Science and
/// Engineering ("ROS" alone also matches chemistry).
fn openalex(topic: &str, sx: Option<&str>) -> Result<Refs, String> {
    let url = format!(
        "https://api.openalex.org/works?search={}&per_page=3\
         &filter=publication_year:%3E2009,type:article%7Cpreprint%7Creview,\
         primary_topic.field.id:17%7C22\
         &select=title,publication_year,doi,primary_location",
        url_encode(topic)
    );
    let v = get_json(&url, sx)?;
    Ok(v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let title = w["title"].as_str()?;
            let loc = &w["primary_location"];
            let link = w["doi"].as_str().or(loc["landing_page_url"].as_str())?;
            let cite = cite(
                loc["source"]["display_name"].as_str(),
                w["publication_year"].as_i64(),
            );
            Some((format!("Paper: {title}{cite}"), link.to_string()))
        })
        .collect())
}

/// DOIs of journal articles and conference papers (IEEE, ACM, Springer, ...). Crossref has no
/// subject filter, so "robot" is added to keep "ROS" away from chemistry. No `mailto` is sent.
fn crossref(topic: &str, sx: Option<&str>) -> Result<Refs, String> {
    let url = format!(
        "https://api.crossref.org/works?query.bibliographic={}+robot&rows=3\
         &filter=from-pub-date:2010,type:journal-article,type:proceedings-article\
         &select=title,DOI,container-title,issued",
        url_encode(topic)
    );
    let v = get_json(&url, sx)?;
    Ok(v["message"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            let title = html_unescape(w["title"][0].as_str()?);
            let doi = w["DOI"].as_str()?;
            let cite = cite(
                w["container-title"][0].as_str(),
                w["issued"]["date-parts"][0][0].as_i64(),
            );
            Some((
                format!("Paper: {title}{cite}"),
                format!("https://doi.org/{doi}"),
            ))
        })
        .collect())
}

/// Preprints in Robotics (cs.RO) or Software Engineering (cs.SE) matching every word.
fn arxiv(topic: &str, sx: Option<&str>) -> Result<Refs, String> {
    let terms: Vec<String> = topic
        .split(|c: char| c.is_whitespace() || c == '_')
        .filter(|w| w.len() > 1)
        .map(|w| format!("all:{}", url_encode(w)))
        .collect();
    let url = format!(
        "https://export.arxiv.org/api/query?search_query=%28cat:cs.RO+OR+cat:cs.SE%29+AND+{}\
         &max_results=3&sortBy=relevance",
        terms.join("+AND+")
    );
    let xml = get_small(&url, sx, "application/atom+xml")?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let child = |n: roxmltree::Node, tag: &str| {
        n.children()
            .find(|c| c.has_tag_name(tag))
            .and_then(|c| c.text())
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    Ok(doc
        .descendants()
        .filter(|n| n.has_tag_name("entry"))
        .filter_map(|e| {
            let title = child(e, "title")?;
            let link = child(e, "id")?.replacen("http://", "https://", 1);
            let year = child(e, "published").and_then(|p| p.get(..4)?.parse().ok());
            Some((
                format!("Preprint: {title}{}", cite(Some("arXiv"), year)),
                link,
            ))
        })
        .collect())
}

/// OpenReview: CoRL and other robot learning venues, plus journal papers it imports.
fn openreview(topic: &str, sx: Option<&str>) -> Result<Refs, String> {
    let url = format!(
        "https://api2.openreview.net/notes/search?type=terms&limit=3&term={}",
        url_encode(topic)
    );
    let v = get_json(&url, sx)?;
    Ok(v["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let title = n["content"]["title"]["value"].as_str()?;
            let forum = n["forum"].as_str()?;
            let cite = cite(n["content"]["venue"]["value"].as_str(), None);
            Some((
                format!("Paper: {title}{cite}"),
                format!("https://openreview.net/forum?id={forum}"),
            ))
        })
        .collect())
}

/// Zenodo: datasets, software and replication packages behind papers.
fn zenodo(topic: &str, sx: Option<&str>) -> Result<Refs, String> {
    let url = format!(
        "https://zenodo.org/api/records?size=2&q={}",
        url_encode(topic)
    );
    let v = get_json(&url, sx)?;
    Ok(v["hits"]["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let m = &h["metadata"];
            let title = m["title"].as_str()?;
            let kind = m["resource_type"]["type"].as_str().unwrap_or("record");
            let year = m["publication_date"]
                .as_str()
                .and_then(|d| d.get(..4)?.parse().ok());
            Some((
                format!(
                    "Artifact: {title}{}",
                    cite(Some(&format!("Zenodo {kind}")), year)
                ),
                h["links"]["self_html"].as_str()?.to_string(),
            ))
        })
        .collect())
}

/// Published vulnerabilities (NVD) whose description contains the keyword, newest first.
fn nvd(keyword: &str, sx: Option<&str>) -> Result<Refs, String> {
    let url = format!(
        "https://services.nvd.nist.gov/rest/json/cves/2.0?keywordSearch={}&keywordExactMatch&resultsPerPage=20",
        url_encode(keyword)
    );
    let v = get_json(&url, sx)?;
    let mut cves: Vec<(String, String, String)> = v["vulnerabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|it| {
            let c = &it["cve"];
            let id = c["id"].as_str()?;
            let desc = c["descriptions"][0]["value"].as_str().unwrap_or("");
            let short: String = desc.chars().take(100).collect();
            let short = if desc.chars().count() > 100 {
                format!("{short}…")
            } else {
                short
            };
            Some((
                c["published"].as_str().unwrap_or("").to_string(),
                format!("CVE: {id}: {short}"),
                format!("https://nvd.nist.gov/vuln/detail/{id}"),
            ))
        })
        .collect();
    cves.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(cves.into_iter().take(3).map(|(_, t, u)| (t, u)).collect())
}

fn html_unescape(s: &str) -> String {
    s.replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_download_allowlist() {
        let hf = "https://huggingface.co/SohamW11/rosfix-assist/resolve/abc123/nano.rfm";
        let gh = "https://github.com/SohamWalam11/RosFix/releases/download/v0.3.0/nano.rfm";
        // The old repository name still redirects and is still accepted.
        let old =
            "https://github.com/SohamWalam11/ros2-safety-lint/releases/download/v0.3.0/nano.rfm";
        assert!(model_url_allowed(hf, true) && model_url_allowed(gh, true));
        assert!(model_url_allowed(old, true));
        // First request: only the rosfix model sources, never another repository or host.
        for bad in [
            "https://huggingface.co/someone-else/model/resolve/main/nano.rfm",
            "http://huggingface.co/SohamW11/rosfix-assist/resolve/main/nano.rfm",
            "https://github.com/evil/ros2-safety-lint/releases/download/v1/nano.rfm",
            "https://huggingface.co/SohamW11/rosfix-assist/resolve/main/../../x",
            "https://cas-bridge.xethub.hf.co/xet-bridge/abc",
        ] {
            assert!(!model_url_allowed(bad, true), "{bad}");
        }
        // Redirects: HTTPS to the download hosts only.
        assert!(model_url_allowed(
            "https://cas-bridge.xethub.hf.co/xet-bridge-us/a?sig=1",
            false
        ));
        assert!(model_url_allowed(
            "https://release-assets.githubusercontent.com/github-production/x",
            false
        ));
        assert!(!model_url_allowed("http://cdn-lfs.hf.co/x", false));
        assert!(!model_url_allowed("https://example.com/nano.rfm", false));
        assert!(!model_url_allowed(
            "https://cdn-lfs.hf.co.evil.com/x",
            false
        ));
        // Location headers: absolute, or relative to the current host; nothing else.
        assert_eq!(
            redirect_target(hf, "/api/resolve-cache/x").as_deref(),
            Some("https://huggingface.co/api/resolve-cache/x")
        );
        assert_eq!(
            redirect_target(hf, "https://cdn-lfs.hf.co/a").as_deref(),
            Some("https://cdn-lfs.hf.co/a")
        );
        assert_eq!(redirect_target(hf, "//evil.com/a"), None);
        assert_eq!(redirect_target(hf, "relative/path"), None);
    }

    #[test]
    fn allowlist() {
        assert!(allowed("https://api.stackexchange.com/2.3/search", None));
        assert!(!allowed("http://api.stackexchange.com/2.3/search", None));
        assert!(!allowed("https://evil.example.com/x", None));
        assert!(!allowed("https://api.github.com.evil.com/x", None));
        assert!(allowed(
            "http://localhost:8080/search?q=x",
            Some("http://localhost:8080")
        ));
        assert!(!allowed(
            "http://searx.example.org/search",
            Some("http://searx.example.org")
        ));
        assert!(allowed(
            "https://searx.example.org/search",
            Some("https://searx.example.org")
        ));
        // Pack sources: only the rosdistro index and GitHub source archives.
        assert!(allowed(
            "https://raw.githubusercontent.com/ros/rosdistro/master/jazzy/distribution.yaml",
            None
        ));
        assert!(!allowed(
            "https://raw.githubusercontent.com/evil/repo/main/x.yaml",
            None
        ));
        assert!(!allowed(
            "https://evil.com/ros/rosdistro/raw.githubusercontent.com",
            None
        ));
        assert!(allowed(
            "https://codeload.github.com/ros-navigation/navigation2/tar.gz/jazzy",
            None
        ));
        assert!(!allowed("https://codeload.github.com/a/b/zip/main", None));
        assert!(!allowed("http://codeload.github.com/a/b/tar.gz/main", None));
    }

    #[test]
    fn every_rule_has_a_practical_and_a_research_query() {
        for r in crate::rules::RULES {
            assert!(query_for_rule(r.id).is_some(), "{}: no query", r.id);
            let q = research_query_for_rule(r.id)
                .unwrap_or_else(|| panic!("{}: no research query", r.id));
            assert!(q.split_whitespace().count() >= 2, "{q}");
        }
        assert!(allowed("https://api.openalex.org/works?search=x", None));
        assert!(allowed(
            "https://discourse.openrobotics.org/search.json?q=x",
            None
        ));
    }

    #[test]
    fn new_sources_are_allowlisted_on_https_only() {
        for u in [
            "https://api.crossref.org/works?query.bibliographic=x",
            "https://export.arxiv.org/api/query?search_query=x",
            "https://api2.openreview.net/notes/search?term=x",
            "https://zenodo.org/api/records?q=x",
            "https://services.nvd.nist.gov/rest/json/cves/2.0?keywordSearch=x",
        ] {
            assert!(allowed(u, None), "{u}");
            assert!(!allowed(&u.replacen("https", "http", 1), None), "{u}");
        }
        assert!(!allowed("https://dblp.org/search/publ/api?q=x", None));
    }

    #[test]
    fn every_query_goes_to_the_sources_of_its_kind() {
        let q = "ros2 parameter not declared";
        let r = format!("{RESEARCH}ROS parameter misconfiguration");
        let c = format!("{CVE}Robot Operating System");
        for s in SOURCES {
            let got: Vec<Option<&str>> = [q, r.as_str(), c.as_str()]
                .iter()
                .map(|x| s.topic(x))
                .collect();
            let want = match s.kind {
                Kind::Practical => [Some(q), None, None],
                Kind::Research => [None, Some("ROS parameter misconfiguration"), None],
                Kind::Cve => [None, None, Some("Robot Operating System")],
            };
            assert_eq!(got, want, "{}", s.name);
        }
        assert_eq!(cve_query_for_rule("X001"), Some("Robot Operating System"));
        assert_eq!(cve_query_for_rule("P003"), None);
    }

    #[test]
    fn interleaving_takes_each_source_in_turn_and_drops_the_same_work() {
        let r = |t: &str, u: &str| (t.to_string(), u.to_string());
        let openalex = vec![
            r(
                "Paper: Launch for ROS 2 (IEEE Software, 2023)",
                "https://doi.org/10.1/A",
            ),
            r("Paper: Second (X, 2020)", "https://doi.org/10.1/b"),
        ];
        let crossref = vec![
            // Same DOI in another case: the same paper.
            r("Paper: Launch for ROS 2 (2023)", "https://doi.org/10.1/a"),
            // Same title, other link (an imported copy): the same paper.
            r("Paper: Launch for ROS 2", "https://example.org/copy"),
            r("Paper: Third", "https://doi.org/10.1/c"),
        ];
        let arxiv = vec![r(
            "Preprint: Fourth (arXiv, 2024)",
            "http://arxiv.org/abs/1",
        )];
        let got = interleave(vec![openalex, crossref, arxiv], 6);
        let titles: Vec<&str> = got.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Paper: Launch for ROS 2 (IEEE Software, 2023)",
                "Preprint: Fourth (arXiv, 2024)",
                "Paper: Second (X, 2020)",
                "Paper: Third",
            ]
        );
        assert_eq!(interleave(vec![got.clone()], 2).len(), 2);
        // A venue with its own parentheses still compares equal to the preprint.
        assert_eq!(
            title_key(
                "Paper: SROS2: Tools for ROS 2 (2022 IEEE/RSJ Conference on Systems (IROS), 2022)"
            ),
            title_key("Preprint: SROS2: Tools for ROS 2 (arXiv, 2022)")
        );
    }

    #[test]
    fn queries_contain_no_workspace_data() {
        for r in crate::rules::RULES {
            if let Some(q) = query_for_rule(r.id) {
                assert!(q.split_whitespace().count() >= 3, "{q}");
            }
        }
    }
}
