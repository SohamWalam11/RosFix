//! Opt-in usage counters: `rosfix telemetry on`.
//!
//! What is collected, and how:
//! - Nothing, unless the user runs `rosfix telemetry on`. It is off by default, and it stays
//!   off in CI and whenever `DO_NOT_TRACK` is set or `ROSFIX_TELEMETRY` is `0`, `false` or
//!   `off`, even after `on`.
//! - Per day, the number of runs of each rosfix command and the number of findings of each
//!   built-in rule. With them go rosfix's version, the operating system and a random install
//!   id. No paths, file contents, package, node or topic names, plugin rule ids, user names or
//!   host names are recorded.
//! - Days are sent once they are over, at most once a day, by the sandboxed `rosfix __fetch`
//!   helper. The helper starts in the background and the run does not wait for it. Its
//!   allowlist accepts exactly [`events_url`], for this one request.
//! - `rosfix telemetry show` prints exactly what the next request would send.
//! - `rosfix telemetry off` deletes the local counters and the install id. It also asks the
//!   server to delete everything stored under that id.
//! - The server (a Cloudflare Worker) does not store IP addresses and deletes days
//!   after 13 months. It publishes only totals ([`stats_url`]).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The collection server: a Cloudflare Worker. With `None`
/// nothing is sent, and `on` only records locally.
pub const ENDPOINT: Option<&str> = Some("https://rosfix-telemetry.walamsoham-46c.workers.dev");

/// Where days are sent: `{ENDPOINT}/v1/events`.
pub fn events_url() -> Option<String> {
    ENDPOINT.map(|e| format!("{e}/v1/events"))
}

/// The published totals: `{ENDPOINT}/v1/stats`.
pub fn stats_url() -> Option<String> {
    ENDPOINT.map(|e| format!("{e}/v1/stats"))
}

/// Format of the request body.
pub const PAYLOAD_VERSION: u32 = 1;
/// Days kept locally while they cannot be sent (no server, or sending failed to start).
const MAX_DAYS: usize = 31;

/// The counters of one day.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Day {
    #[serde(default)]
    pub commands: BTreeMap<String, u64>,
    #[serde(default)]
    pub rules: BTreeMap<String, u64>,
    /// Runs per ROS 2 distribution (`ROS_DISTRO`), only for the distributions in [`DISTROS`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub distros: BTreeMap<String, u64>,
    /// Fix outcomes: `written` (verified fixes written) and `reverted` (fixes undone later).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fixes: BTreeMap<String, u64>,
    /// Runs per UTC hour of the day, `"00"` to `"23"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub hours: BTreeMap<String, u64>,
}

/// The distributions counted. Any other `ROS_DISTRO` value is not recorded.
pub const DISTROS: &[&str] = &[
    "foxy", "galactic", "humble", "iron", "jazzy", "kilted", "lyrical", "rolling",
];

/// What a run adds besides its command and rules.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// The value of `ROS_DISTRO`, if set.
    pub distro: Option<String>,
    /// Verified fixes this run wrote.
    pub fixes_written: u64,
    /// Findings an earlier `fix --write` had removed that this run found again.
    pub fixes_reverted: u64,
}

/// The local state file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub enabled: bool,
    /// Random, created by `on` and deleted by `off`.
    #[serde(default)]
    pub id: String,
    /// Counters by UTC date (`YYYY-MM-DD`), not sent yet.
    #[serde(default)]
    pub days: BTreeMap<String, Day>,
    /// Days were sent under this id, so `off` asks the server to delete them.
    #[serde(default)]
    pub sent: bool,
}

/// The state file, in rosfix's cache directory.
pub fn path() -> Option<PathBuf> {
    Some(crate::pack::cache_root()?.join("telemetry.json"))
}

pub fn load() -> State {
    path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save(state: &State) -> Result<(), String> {
    let p = path().ok_or("no cache directory")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// CI services, by the variable each one sets.
const CI_VARS: &[&str] = &[
    "CI",
    "GITHUB_ACTIONS",
    "GITLAB_CI",
    "BUILDKITE",
    "CIRCLECI",
    "TRAVIS",
    "JENKINS_URL",
    "TF_BUILD",
    "TEAMCITY_VERSION",
    "BITBUCKET_BUILD_NUMBER",
    "CODEBUILD_BUILD_ID",
    "DRONE",
];

/// Why the environment turns telemetry off, if it does. `var` reads a variable.
pub fn env_off(var: impl Fn(&str) -> Option<String>) -> Option<String> {
    let set = |k: &str| var(k).filter(|v| !v.is_empty());
    if set("DO_NOT_TRACK").is_some_and(|v| v != "0" && !v.eq_ignore_ascii_case("false")) {
        return Some("DO_NOT_TRACK is set".into());
    }
    if let Some(v) = set("ROSFIX_TELEMETRY")
        && matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        )
    {
        return Some(format!("ROSFIX_TELEMETRY={v}"));
    }
    CI_VARS
        .iter()
        .find(|k| set(k).is_some_and(|v| v != "0" && !v.eq_ignore_ascii_case("false")))
        .map(|k| format!("running in CI ({k} is set)"))
}

fn env_var(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

/// A command name as recorded: rosfix's own command names only.
fn command_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 20
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

/// Adds one run of `command`, with the findings per rule of its analysis (if any), to the
/// day `date`. Rules that are not built in (plugin rules) are left out.
pub fn add(state: &mut State, date: &str, command: &str, rules: &BTreeMap<String, usize>) {
    let day = state.days.entry(date.to_string()).or_default();
    if command_ok(command) {
        *day.commands.entry(command.to_string()).or_default() += 1;
    }
    for (r, n) in rules {
        if let Some(rule) = crate::rules::find(r) {
            *day.rules.entry(rule.id.to_string()).or_default() += *n as u64;
        }
    }
    while state.days.len() > MAX_DAYS {
        let first = state.days.keys().next().cloned().unwrap_or_default();
        state.days.remove(&first);
    }
}

/// Adds a run at the UTC hour `hour` (`"00"` to `"23"`) to the day `date`.
pub fn note_hour(state: &mut State, date: &str, hour: &str) {
    let valid = hour.len() == 2 && hour.parse::<u8>().is_ok_and(|h| h < 24);
    if valid {
        let day = state.days.entry(date.to_string()).or_default();
        *day.hours.entry(hour.to_string()).or_default() += 1;
    }
}

/// Adds a run's distribution and fix outcomes to the day `date`.
pub fn note(state: &mut State, date: &str, outcome: &Outcome) {
    let day = state.days.entry(date.to_string()).or_default();
    if let Some(d) = outcome.distro.as_deref().filter(|d| DISTROS.contains(d)) {
        *day.distros.entry(d.to_string()).or_default() += 1;
    }
    for (key, n) in [
        ("written", outcome.fixes_written),
        ("reverted", outcome.fixes_reverted),
    ] {
        if n > 0 {
            *day.fixes.entry(key.to_string()).or_default() += n;
        }
    }
}

/// The request body for the days before `today`, or `None` when there are none.
pub fn payload(state: &State, today: &str) -> Option<Value> {
    let days: Vec<Value> = state
        .days
        .iter()
        .filter(|(d, _)| d.as_str() < today)
        .map(|(d, c)| {
            let mut day = json!({"date": d, "commands": c.commands, "rules": c.rules});
            if !c.distros.is_empty() {
                day["distros"] = json!(c.distros);
            }
            if !c.fixes.is_empty() {
                day["fixes"] = json!(c.fixes);
            }
            if !c.hours.is_empty() {
                day["hours"] = json!(c.hours);
            }
            day
        })
        .collect();
    (!days.is_empty()).then(|| {
        json!({
            "v": PAYLOAD_VERSION,
            "id": state.id,
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "days": days,
        })
    })
}

/// A new random install id: 32 hex digits from the operating system's random seed.
fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let half = || {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.write_u32(std::process::id());
        h.finish()
    };
    format!("{:016x}{:016x}", half(), half())
}

/// Records this run, then starts sending the finished days. Never fails the run and never
/// waits for the network.
pub fn record(command: &str, rules: &BTreeMap<String, usize>, outcome: &Outcome) {
    if env_off(env_var).is_some() {
        return;
    }
    let mut state = load();
    if !state.enabled || state.id.is_empty() {
        return;
    }
    // `YYYY-MM-DD HH:MM`, UTC.
    let now = crate::history::utc(crate::history::now());
    let today = now[..10].to_string();
    add(&mut state, &today, command, rules);
    note(&mut state, &today, outcome);
    note_hour(&mut state, &today, &now[11..13]);
    let body = events_url().and_then(|url| Some((url, payload(&state, &today)?)));
    if let Some((url, body)) = &body {
        // Sent days are removed first: a request that fails loses them instead of counting
        // them twice.
        state.days.retain(|d, _| d.as_str() >= today.as_str());
        state.sent = true;
        if save(&state).is_ok() {
            send(url, body);
        }
        return;
    }
    let _ = save(&state);
}

/// Starts the helper with one POST and does not wait for it.
fn send(url: &str, body: &Value) {
    let req = crate::assist::online::FetchRequest {
        posts: vec![crate::assist::online::PostRequest {
            url: url.to_string(),
            body: body.to_string(),
        }],
        ..Default::default()
    };
    let _ = crate::assist::online::spawn_helper(&req);
}

/// `rosfix telemetry on`.
pub fn enable() -> Result<String, String> {
    let mut state = load();
    if !state.enabled || state.id.is_empty() {
        state = State {
            enabled: true,
            id: new_id(),
            ..Default::default()
        };
        save(&state)?;
    }
    let mut msg = "Telemetry is on. Thank you. `rosfix telemetry show` prints what is sent; \
                   `rosfix telemetry off` turns it off and deletes it."
        .to_string();
    if let Some(why) = env_off(env_var) {
        msg.push_str(&format!(
            "\nNothing is recorded in this environment: {why}."
        ));
    }
    if ENDPOINT.is_none() {
        msg.push_str("\nThis build has no telemetry server, so counters stay on this machine.");
    }
    Ok(msg)
}

/// `rosfix telemetry off`: deletes the local state and asks the server to delete the id.
pub fn disable() -> Result<String, String> {
    let state = load();
    if let Some(p) = path()
        && p.exists()
    {
        std::fs::remove_file(&p).map_err(|e| e.to_string())?;
    }
    let mut msg =
        "Telemetry is off. The local counters and the install id are deleted.".to_string();
    if state.sent
        && !state.id.is_empty()
        && let Some(url) = events_url()
    {
        send(
            &url,
            &json!({"v": PAYLOAD_VERSION, "id": state.id, "delete": true}),
        );
        msg.push_str(" The server was asked to delete the days sent under that id.");
    }
    Ok(msg)
}

/// `rosfix telemetry` (status).
pub fn status() -> String {
    let state = load();
    let mut out = vec![format!(
        "Telemetry: {}",
        if state.enabled {
            "on"
        } else {
            "off (the default)"
        }
    )];
    if let Some(why) = env_off(env_var) {
        out.push(format!("Turned off by the environment: {why}."));
    }
    if state.enabled {
        out.push(format!("Install id: {}", state.id));
        out.push(format!("Days not sent yet: {}", state.days.len()));
    }
    out.push(format!(
        "Server: {}",
        ENDPOINT.unwrap_or("none in this build (nothing is sent)")
    ));
    if let Some(p) = path() {
        out.push(format!("State file: {}", p.display()));
    }
    out.push("`rosfix telemetry show` prints what the next request would send.".into());
    out.join("\n")
}

/// `rosfix telemetry show`: the body of the next request, with today included as it stands.
pub fn show() -> String {
    let state = load();
    if !state.enabled {
        return "Telemetry is off: nothing is recorded or sent.".into();
    }
    // Today is sent tomorrow; show it too, so the user sees everything recorded.
    match payload(&state, "9999-12-31") {
        Some(v) => serde_json::to_string_pretty(&v).unwrap_or_default(),
        None => "Nothing recorded yet.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn the_environment_turns_it_off() {
        assert_eq!(env_off(env(&[])), None);
        assert!(env_off(env(&[("DO_NOT_TRACK", "1")])).is_some());
        assert_eq!(env_off(env(&[("DO_NOT_TRACK", "0")])), None);
        assert!(env_off(env(&[("ROSFIX_TELEMETRY", "off")])).is_some());
        assert_eq!(env_off(env(&[("ROSFIX_TELEMETRY", "1")])), None);
        assert!(
            env_off(env(&[("GITHUB_ACTIONS", "true")]))
                .unwrap()
                .contains("CI")
        );
        assert!(env_off(env(&[("CI", "1")])).is_some());
        assert_eq!(env_off(env(&[("CI", "false")])), None);
    }

    #[test]
    fn only_command_names_and_built_in_rules_are_counted() {
        let mut s = State {
            enabled: true,
            id: "ab".repeat(16),
            ..Default::default()
        };
        let rules: BTreeMap<String, usize> =
            [("P004".to_string(), 3), ("MYCO_X1".to_string(), 5)].into();
        add(&mut s, "2026-12-08", "check", &rules);
        add(&mut s, "2026-12-08", "/home/me/ws", &BTreeMap::new());
        add(&mut s, "2026-12-09", "mcp", &BTreeMap::new());
        let d = &s.days["2026-12-08"];
        assert_eq!(d.commands, [("check".to_string(), 1)].into());
        assert_eq!(d.rules, [("P004".to_string(), 3)].into());
        // Only finished days are sent.
        let p = payload(&s, "2026-12-09").unwrap();
        assert_eq!(p["days"].as_array().unwrap().len(), 1);
        assert_eq!(p["days"][0]["date"], "2026-12-08");
        assert_eq!(p["id"], "ab".repeat(16));
        assert_eq!(p["v"], PAYLOAD_VERSION);
        assert!(payload(&s, "2026-12-08").is_none());
        let text = p.to_string();
        assert!(!text.contains("home") && !text.contains("MYCO"), "{text}");
    }

    #[test]
    fn known_distributions_and_fix_outcomes_are_counted() {
        let mut s = State::default();
        let run = |distro: &str, written, reverted| Outcome {
            distro: Some(distro.to_string()),
            fixes_written: written,
            fixes_reverted: reverted,
        };
        note(&mut s, "2026-12-08", &run("jazzy", 2, 0));
        note(&mut s, "2026-12-08", &run("my-company-distro", 0, 1));
        let d = &s.days["2026-12-08"];
        assert_eq!(d.distros, [("jazzy".to_string(), 1)].into());
        assert_eq!(
            d.fixes,
            [("reverted".to_string(), 1), ("written".to_string(), 2)].into()
        );
        let p = payload(&s, "2026-12-09").unwrap();
        assert_eq!(p["days"][0]["distros"]["jazzy"], 1);
        assert!(!p.to_string().contains("my-company"));
        // A day without them sends neither key.
        note(&mut s, "2026-12-09", &Outcome::default());
        let p = payload(&s, "2026-12-10").unwrap();
        assert!(p["days"][1].get("distros").is_none() && p["days"][1].get("fixes").is_none());
    }

    #[test]
    fn runs_are_counted_per_utc_hour() {
        let mut s = State::default();
        note_hour(&mut s, "2026-12-08", "09");
        note_hour(&mut s, "2026-12-08", "09");
        note_hour(&mut s, "2026-12-08", "24");
        note_hour(&mut s, "2026-12-08", "9");
        assert_eq!(s.days["2026-12-08"].hours, [("09".to_string(), 2)].into());
        let p = payload(&s, "2026-12-09").unwrap();
        assert_eq!(p["days"][0]["hours"]["09"], 2);
        assert_eq!(
            crate::history::utc(0),
            "1970-01-01 00:00",
            "record() slices [11..13]"
        );
    }

    #[test]
    fn at_most_a_month_of_days_is_kept() {
        let mut s = State::default();
        for d in 1..=40 {
            add(
                &mut s,
                &format!("2026-01-{d:02}"),
                "check",
                &BTreeMap::new(),
            );
        }
        assert_eq!(s.days.len(), MAX_DAYS);
        assert_eq!(s.days.keys().next().unwrap(), "2026-01-10");
    }

    #[test]
    fn the_helper_posts_only_to_the_events_url() {
        use crate::assist::online::{allowed, post_allowed};
        for url in [
            "https://example.com/v1/events",
            "http://example.com/v1/events",
            "https://api.github.com/v1/events",
        ] {
            assert!(!post_allowed(url), "{url}");
        }
        if let (Some(events), Some(stats)) = (events_url(), stats_url()) {
            assert!(post_allowed(&events));
            assert!(!post_allowed(&stats));
            assert!(!allowed(&stats, None));
            assert!(!allowed(&format!("{stats}?x=1"), None));
        }
    }

    #[test]
    fn ids_are_random_hex() {
        let (a, b) = (new_id(), new_id());
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }
}
