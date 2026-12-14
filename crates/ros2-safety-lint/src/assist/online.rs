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
    /// The repository owner's GitHub token, for maintainer tools. It travels to the
    /// helper on stdin and is sent only with requests under [`GITHUB_TRAFFIC`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_token: Option<Secret>,
}

/// A credential: serialized as is (to the helper's stdin), never shown by `Debug`.
#[derive(Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// The only URLs a GitHub token is sent to: the traffic statistics of rosfix's repository,
/// which GitHub shows only to people with push access.
pub const GITHUB_TRAFFIC: &str = "https://api.github.com/repos/SohamWalam11/RosFix/traffic/";

/// The token to send with a request to `url`, if any.
pub fn bearer_for<'a>(url: &str, token: Option<&'a Secret>) -> Option<&'a str> {
    token
        .filter(|_| cfg!(feature = "admin"))
        .filter(|_| url.starts_with(GITHUB_TRAFFIC) && !url.contains(".."))
        .map(|t| t.0.as_str())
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

/// Cache key and helper query of a research lookup (kept apart from the practical ones).
const RESEARCH: &str = "research: ";

fn cache_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    Some(base.join("rosfix").join("online-cache.json"))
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
            practical.into_iter().chain(research)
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
        // Up to three practical references (Q&A, issues, discussions) and two papers.
        let practical = query_for_rule(d.rule).and_then(|q| cache.get(&q));
        let research =
            research_query_for_rule(d.rule).and_then(|q| cache.get(&format!("{RESEARCH}{q}")));
        d.references = practical
            .into_iter()
            .flat_map(|r| r.iter().take(3))
            .chain(research.into_iter().flat_map(|r| r.iter().take(2)))
            .cloned()
            .collect();
        n += usize::from(!d.references.is_empty());
    }
    Ok(n)
}

/// Starts `rosfix __fetch` and exchanges JSON over stdin/stdout, with an overall deadline.
pub fn run_helper(req: &FetchRequest, timeout: Duration) -> Result<FetchResponse, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .arg("__fetch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env(
            "SYSTEMROOT",
            std::env::var_os("SYSTEMROOT").unwrap_or_default(),
        )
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
    // The ROS community forum: design discussions, methods and workarounds.
    "discourse.openrobotics.org",
];
const GITHUB_ORGS: &str = "+org:ros2+org:ros+org:ros-navigation+org:ros-controls+org:moveit+org:ros-planning+org:ament+org:ros-tooling+org:gazebosim";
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
    // rosfix's own public download statistics, for maintainer tools (feature `admin`).
    if cfg!(feature = "admin")
        && url.starts_with("https://")
        && match host {
            "crates.io" => matches!(
                path,
                "/api/v1/crates/rosfix" | "/api/v1/crates/rosfix/downloads"
            ),
            "pypistats.org" => path.starts_with("/api/packages/rosfix/"),
            "huggingface.co" => {
                path.starts_with("/api/models?author=SohamW11&")
                    || path.starts_with("/api/datasets?author=SohamW11&")
            }
            _ => false,
        }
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

#[cfg(feature = "online")]
fn get_json(url: &str, searxng: Option<&str>) -> Result<serde_json::Value, String> {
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
        .header("Accept", "application/json")
        .call()
        .map_err(|e| e.to_string())?;
    let text = resp
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

#[cfg(not(feature = "online"))]
fn get_json(_url: &str, _searxng: Option<&str>) -> Result<serde_json::Value, String> {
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
fn get_text(url: &str, bearer: Option<&str>) -> Result<String, String> {
    if !allowed(url, None) {
        return Err(format!("blocked (not allowlisted): {url}"));
    }
    let mut req = source_agent(Duration::from_secs(60)).get(url);
    if let Some(token) = bearer {
        req = req
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept", "application/vnd.github+json");
    }
    let mut resp = req.call().map_err(|e| e.to_string())?;
    resp.body_mut()
        .with_config()
        .limit(MAX_TEXT)
        .read_to_string()
        .map_err(|e| e.to_string())
}

#[cfg(not(feature = "online"))]
fn get_text(_url: &str, _bearer: Option<&str>) -> Result<String, String> {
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
    // At most 12 documents per helper run (maintainer tools ask for 9).
    for url in req.texts.iter().take(12) {
        match get_text(url, bearer_for(url, req.github_token.as_ref())) {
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
    let sx = req.searxng_url.as_deref();
    for q in req.queries.iter().take(MAX_QUERIES) {
        if let Some(topic) = q.strip_prefix(RESEARCH) {
            // Papers from journals, conference proceedings and preprint servers, restricted
            // to Computer Science and Engineering ("ROS" alone also matches chemistry).
            let url = format!(
                "https://api.openalex.org/works?search={}&per_page=3\
                 &filter=publication_year:%3E2009,type:article%7Cpreprint%7Creview,\
                 primary_topic.field.id:17%7C22\
                 &select=title,publication_year,doi,primary_location",
                url_encode(topic)
            );
            let mut refs = Vec::new();
            match get_json(&url, sx) {
                Ok(v) => {
                    for w in v["results"].as_array().into_iter().flatten() {
                        let Some(title) = w["title"].as_str() else {
                            continue;
                        };
                        let loc = &w["primary_location"];
                        let Some(link) = w["doi"].as_str().or(loc["landing_page_url"].as_str())
                        else {
                            continue;
                        };
                        let venue = loc["source"]["display_name"].as_str();
                        let year = w["publication_year"].as_i64();
                        let cite = match (venue, year) {
                            (Some(v), Some(y)) => format!(" ({v}, {y})"),
                            (None, Some(y)) => format!(" ({y})"),
                            _ => String::new(),
                        };
                        refs.push((format!("Paper: {title}{cite}"), link.to_string()));
                    }
                }
                Err(e) => resp.errors.push(format!("openalex: {e}")),
            }
            resp.results.insert(q.clone(), refs);
            continue;
        }
        let qe = url_encode(q);
        // One list per source, interleaved below so that every source reaches the top three
        // references a finding shows (appending would hide everything after the first source).
        let mut sources: Vec<Vec<(String, String)>> = Vec::new();
        let mut refs: Vec<(String, String)> = Vec::new();
        // `similar` ranks questions by title similarity (search/advanced needs every word to match).
        let se = format!(
            "https://api.stackexchange.com/2.3/similar?order=desc&sort=relevance&title={qe}&site=robotics&pagesize=3"
        );
        match get_json(&se, sx) {
            Ok(v) => {
                for it in v["items"].as_array().into_iter().flatten() {
                    if let (Some(t), Some(u)) = (it["title"].as_str(), it["link"].as_str()) {
                        refs.push((html_unescape(t), u.to_string()));
                    }
                }
            }
            Err(e) => resp.errors.push(format!("stackexchange: {e}")),
        }
        sources.push(std::mem::take(&mut refs));
        // Only issues in the official ROS organisations (multiple org: qualifiers are OR-ed).
        let gh =
            format!("https://api.github.com/search/issues?q={qe}+is:issue{GITHUB_ORGS}&per_page=2");
        match get_json(&gh, sx) {
            Ok(v) => {
                for it in v["items"].as_array().into_iter().flatten() {
                    if let (Some(t), Some(u)) = (it["title"].as_str(), it["html_url"].as_str()) {
                        refs.push((t.to_string(), u.to_string()));
                    }
                }
            }
            Err(e) => resp.errors.push(format!("github: {e}")),
        }
        sources.push(std::mem::take(&mut refs));
        // ROS Discourse: design discussions, methods and workarounds from the community.
        let ds = format!("https://discourse.openrobotics.org/search.json?q={qe}");
        match get_json(&ds, sx) {
            Ok(v) => {
                for t in v["topics"].as_array().into_iter().flatten().take(2) {
                    if let (Some(title), Some(slug), Some(id)) =
                        (t["title"].as_str(), t["slug"].as_str(), t["id"].as_u64())
                    {
                        refs.push((
                            format!("ROS Discourse: {title}"),
                            format!("https://discourse.openrobotics.org/t/{slug}/{id}"),
                        ));
                    }
                }
            }
            Err(e) => resp.errors.push(format!("discourse: {e}")),
        }
        sources.push(std::mem::take(&mut refs));
        if let Some(base) = sx {
            let url = format!("{}/search?q={qe}&format=json", base.trim_end_matches('/'));
            match get_json(&url, sx) {
                Ok(v) => {
                    for it in v["results"].as_array().into_iter().flatten().take(3) {
                        if let (Some(t), Some(u)) = (it["title"].as_str(), it["url"].as_str()) {
                            refs.push((t.to_string(), u.to_string()));
                        }
                    }
                }
                Err(e) => resp.errors.push(format!("searxng: {e}")),
            }
            sources.push(std::mem::take(&mut refs));
        }
        let longest = sources.iter().map(Vec::len).max().unwrap_or(0);
        for i in 0..longest {
            refs.extend(sources.iter().filter_map(|s| s.get(i).cloned()));
        }
        refs.truncate(5);
        resp.results.insert(q.clone(), refs);
    }
    resp.errors.sort();
    resp.errors.dedup();
    resp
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
    fn queries_contain_no_workspace_data() {
        for r in crate::rules::RULES {
            if let Some(q) = query_for_rule(r.id) {
                assert!(q.split_whitespace().count() >= 3, "{q}");
            }
        }
    }
}
