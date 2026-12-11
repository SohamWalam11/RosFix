//! The maintainer console (feature `admin`, not in released builds), with rosfix's download counts from the public
//! statistics of crates.io, PyPI (through pypistats.org) and Hugging Face, and the unique
//! cloners and visitors of its GitHub repository.
//!
//! What it is and is not:
//! - Every download number is a **download event** counted by a package index. It is neither
//!   an installation nor a person: one user can download many times (CI, mirrors, upgrades),
//!   and one download can be installed on many machines. The channels overlap, so their counts
//!   are shown side by side and never added into a "users" figure.
//! - The only unique counts are GitHub's: distinct accounts or machines that cloned or viewed
//!   the repository, per day, per week and over the 14 days GitHub keeps. They are people (or
//!   CI jobs) who fetched the source, not people running rosfix. No monthly figure exists.
//! - rosfix has no telemetry. Installations, active use and retention cannot be measured from
//!   these sources, so the console does not show them.
//! - Download counts are public. GitHub's traffic needs the repository owner's token, taken
//!   from the environment or `gh` at run time; nothing secret is in the binary. Without one,
//!   the GitHub part is skipped.
//! - The requests go through the sandboxed `rosfix __fetch` helper, whose allowlist accepts
//!   exactly these statistics URLs (see `assist::online::allowed`), and which sends the token
//!   only to GitHub's traffic URLs. Nothing about the machine or a workspace is sent.
//! - A value a source does not provide (PyPI downloads per version, Hugging Face downloads
//!   for 7 or 90 days, days missing from a series) is `null` and shown as "not available",
//!   never as 0.

use serde_json::{json, Value};
use std::collections::BTreeMap;

/// Payload format of the console page and of `--export json`.
pub const PAYLOAD_VERSION: u32 = 1;

/// The statistics URLs, by source key.
pub const CRATE_URL: &str = "https://crates.io/api/v1/crates/rosfix";
pub const CRATE_DAILY_URL: &str = "https://crates.io/api/v1/crates/rosfix/downloads";
pub const PYPI_URL: &str = "https://pypistats.org/api/packages/rosfix/overall";
pub const HF_MODELS_URL: &str =
    "https://huggingface.co/api/models?author=SohamW11&expand%5B%5D=downloads&expand%5B%5D=downloadsAllTime&expand%5B%5D=lastModified";
pub const HF_DATASETS_URL: &str =
    "https://huggingface.co/api/datasets?author=SohamW11&expand%5B%5D=downloads&expand%5B%5D=downloadsAllTime&expand%5B%5D=lastModified";

/// Every URL the console requests.
pub const URLS: [&str; 5] = [
    CRATE_URL,
    CRATE_DAILY_URL,
    PYPI_URL,
    HF_MODELS_URL,
    HF_DATASETS_URL,
];

/// GitHub's traffic statistics of the repository (owner only), under
/// `assist::online::GITHUB_TRAFFIC`.
pub const GH_CLONES_DAY: &str =
    "https://api.github.com/repos/SohamWalam11/RosFix/traffic/clones?per=day";
pub const GH_CLONES_WEEK: &str =
    "https://api.github.com/repos/SohamWalam11/RosFix/traffic/clones?per=week";
pub const GH_VIEWS_DAY: &str =
    "https://api.github.com/repos/SohamWalam11/RosFix/traffic/views?per=day";
pub const GH_VIEWS_WEEK: &str =
    "https://api.github.com/repos/SohamWalam11/RosFix/traffic/views?per=week";
pub const GH_URLS: [&str; 4] = [GH_CLONES_DAY, GH_CLONES_WEEK, GH_VIEWS_DAY, GH_VIEWS_WEEK];

/// Days of daily history crates.io returns.
const CRATES_DAYS: i64 = 90;
/// Days of daily history pypistats keeps. Like crates.io, it lists only days with downloads,
/// so a day inside this window without a record is shown as a gap and left out of sums.
const PYPI_DAYS: i64 = 180;
/// Days of traffic GitHub keeps.
const GITHUB_DAYS: i64 = 14;

/// Fetches the statistics through the `rosfix __fetch` helper: the answers by URL, and one
/// message per URL that failed. With a GitHub token, the repository's traffic is fetched too.
pub fn fetch(github_token: Option<String>) -> (BTreeMap<String, String>, Vec<String>) {
    use crate::assist::online::{run_helper, FetchRequest, Secret};
    let github = github_token.is_some();
    let req = FetchRequest {
        texts: URLS
            .iter()
            .chain(GH_URLS.iter().filter(|_| github))
            .map(|u| u.to_string())
            .collect(),
        github_token: github_token.map(Secret),
        ..Default::default()
    };
    match run_helper(&req, std::time::Duration::from_secs(60)) {
        Ok(resp) => (resp.texts.into_iter().collect(), resp.errors),
        Err(e) => (BTreeMap::new(), vec![e]),
    }
}

/// Days since 1970-01-01 of a `YYYY-MM-DD` date.
fn day_number(date: &str) -> Option<i64> {
    let mut it = date.get(..10)?.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm), the inverse of `history::utc`.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn date_of(day: i64) -> String {
    crate::history::utc(u64::try_from(day.max(0)).unwrap_or(0) * 86_400)[..10].to_string()
}

/// A daily series: the first day it covers and one value per day (`None`: the source has no
/// record for that day).
#[derive(Debug, Default, PartialEq)]
struct Series {
    start: i64,
    values: Vec<Option<u64>>,
}

impl Series {
    fn from_days(days: &BTreeMap<i64, u64>, start: i64, end: i64) -> Series {
        Series {
            start,
            values: (start..=end).map(|d| days.get(&d).copied()).collect(),
        }
    }

    /// The sum over days `from..=to` and the number of days without a record, or `None` when
    /// the range starts before the series does (that part is unknown, not zero).
    fn sum(&self, from: i64, to: i64) -> Option<(u64, usize)> {
        if from < self.start || self.values.is_empty() {
            return None;
        }
        let (mut total, mut missing) = (0, 0);
        for d in from..=to {
            match self.values.get(usize::try_from(d - self.start).ok()?) {
                Some(Some(v)) => total += v,
                _ => missing += 1,
            }
        }
        Some((total, missing))
    }

    fn json(&self) -> Value {
        Value::Array(
            self.values
                .iter()
                .enumerate()
                .map(|(i, v)| json!({"date": date_of(self.start + i as i64), "downloads": v}))
                .collect(),
        )
    }
}

/// A count over the period and the previous period of the same length, with its definition.
fn windowed(s: &Series, days: Option<i64>, today: i64) -> Value {
    let Some(n) = days else {
        return Value::Null;
    };
    let now = s.sum(today - n + 1, today);
    let before = s.sum(today - 2 * n + 1, today - n);
    json!({
        "downloads": now.map(|x| x.0),
        "missing_days": now.map(|x| x.1),
        "previous": before.map(|x| x.0),
    })
}

fn parse(texts: &BTreeMap<String, String>, url: &str) -> Result<Value, String> {
    let text = texts.get(url).ok_or("no answer")?;
    serde_json::from_str(text).map_err(|e| format!("not JSON: {e}"))
}

/// One kind of GitHub traffic (`key`: `clones` or `views`) from its per-day answer and, if it
/// came, its per-week answer. Each day and week carries GitHub's own unique count; days
/// without a record in the 14 days GitHub keeps are `null`.
fn traffic(day: &Value, week: Option<&Value>, key: &str, today: i64) -> Value {
    let start = today - GITHUB_DAYS + 1;
    let row = |r: &Value| {
        Some((
            r["timestamp"].as_str().and_then(day_number)?,
            r["count"].as_u64()?,
            r["uniques"].as_u64()?,
        ))
    };
    let by_day: BTreeMap<i64, (u64, u64)> = day[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(row)
        .map(|(d, c, u)| (d, (c, u)))
        .collect();
    let daily: Vec<Value> = (start..=today)
        .map(|d| {
            let (c, u) = by_day.get(&d).copied().unzip();
            json!({"date": date_of(d), "count": c, "uniques": u})
        })
        .collect();
    let latest = by_day
        .range(start..=today)
        .next_back()
        .map(|(d, (c, u))| json!({"date": date_of(*d), "count": c, "uniques": u, "complete": *d < today}));
    // A week is complete when it lies inside the 14 days and has ended.
    let weekly = week.map(|w| {
        w[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(row)
            .map(|(d, c, u)| {
                json!({"week_start": date_of(d), "count": c, "uniques": u,
                       "complete": d >= start && d + 6 < today})
            })
            .collect::<Vec<_>>()
    });
    json!({
        "count_14d": day["count"],
        "uniques_14d": day["uniques"],
        "latest_day": latest,
        "daily": daily,
        "weekly": weekly,
    })
}

/// The console's data from the fetched answers (`texts` by URL), for the last `days` days
/// before `now` (`None`: everything the sources keep). `github` says whether a GitHub token
/// was available, so that a skipped GitHub part is not reported as a failure.
pub fn report(
    texts: &BTreeMap<String, String>,
    errors: &[String],
    days: Option<u64>,
    now: u64,
    github: bool,
) -> Value {
    let today = i64::try_from(now / 86_400).unwrap_or(0);
    let days = days.map(|d| i64::try_from(d).unwrap_or(i64::MAX / 4));
    let mut sources = Vec::new();
    let mut status = |key: &str, name: &str, url: &str, r: &Result<Value, String>| {
        let error = r.as_ref().err().map(|e| {
            // The helper reports a failure as text that names the URL.
            errors
                .iter()
                .find(|m| m.contains(url))
                .cloned()
                .unwrap_or_else(|| e.clone())
        });
        sources.push(
            json!({"key": key, "name": name, "url": url, "ok": error.is_none(), "error": error}),
        );
    };

    // ---- crates.io: the all-time total, per-version totals and 90 days of daily counts
    let krate = parse(texts, CRATE_URL);
    status("crates", "crates.io crate", CRATE_URL, &krate);
    let daily = parse(texts, CRATE_DAILY_URL);
    status(
        "crates_daily",
        "crates.io daily downloads",
        CRATE_DAILY_URL,
        &daily,
    );
    let crates = krate.as_ref().ok().map(|k| {
        let versions: Vec<Value> = k["versions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|v| {
                json!({
                    "version": v["num"],
                    "downloads": v["downloads"],
                    "published": v["created_at"].as_str().and_then(|s| s.get(..10)),
                    "yanked": v["yanked"],
                })
            })
            .collect();
        json!({
            "total": k["crate"]["downloads"],
            "recent_90d": k["crate"]["recent_downloads"],
            "latest": k["crate"]["max_version"],
            "versions": versions,
        })
    });
    let crates_series = daily.as_ref().ok().map(|d| {
        let mut by_day: BTreeMap<i64, u64> = BTreeMap::new();
        let rows = d["version_downloads"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(
                d["meta"]["extra_downloads"]
                    .as_array()
                    .into_iter()
                    .flatten(),
            );
        for r in rows {
            if let (Some(day), Some(n)) = (
                r["date"].as_str().and_then(day_number),
                r["downloads"].as_u64(),
            ) {
                *by_day.entry(day).or_default() += n;
            }
        }
        Series::from_days(&by_day, today - CRATES_DAYS + 1, today)
    });

    // ---- PyPI: daily downloads with and without mirrors, as long as pypistats keeps them
    let pypi = parse(texts, PYPI_URL);
    status("pypi", "PyPI (pypistats.org)", PYPI_URL, &pypi);
    let pypi_series = pypi.as_ref().ok().map(|p| {
        let mut by: BTreeMap<&str, BTreeMap<i64, u64>> = BTreeMap::new();
        for r in p["data"].as_array().into_iter().flatten() {
            if let (Some(cat), Some(day), Some(n)) = (
                r["category"].as_str(),
                r["date"].as_str().and_then(day_number),
                r["downloads"].as_u64(),
            ) {
                *by.entry(cat).or_default().entry(day).or_default() += n;
            }
        }
        let first = by
            .values()
            .filter_map(|m| m.keys().next())
            .min()
            .copied()
            .unwrap_or(today);
        let last = by
            .values()
            .filter_map(|m| m.keys().next_back())
            .max()
            .copied()
            .unwrap_or(today);
        let start = last - PYPI_DAYS + 1;
        let get =
            |cat: &str| Series::from_days(by.get(cat).unwrap_or(&BTreeMap::new()), start, last);
        (get("without_mirrors"), get("with_mirrors"), first, last)
    });

    // ---- Hugging Face: downloads in the last 30 days and all-time, per repository
    let mut hf = |url: &str, key: &str, name: &str| {
        let r = parse(texts, url);
        status(key, name, url, &r);
        r.ok().map(|v| {
            v.as_array()
                .into_iter()
                .flatten()
                .map(|m| {
                    json!({
                        "id": m["id"],
                        "downloads_30d": m["downloads"],
                        "downloads_all_time": m["downloadsAllTime"],
                        "last_modified": m["lastModified"].as_str().and_then(|s| s.get(..10)),
                    })
                })
                .collect::<Vec<_>>()
        })
    };
    let models = hf(HF_MODELS_URL, "hf_models", "Hugging Face models");
    let datasets = hf(HF_DATASETS_URL, "hf_datasets", "Hugging Face datasets");

    let crates_json = crates_series.as_ref().map(|s| {
        json!({
            "window": windowed(s, days, today),
            "daily": s.json(),
        })
    });
    let pypi_json = pypi_series.as_ref().map(|(clean, all, first, last)| {
        // pypistats publishes a day once it is over: count periods up to its latest day.
        let (window, window_all) = (windowed(clean, days, *last), windowed(all, days, *last));
        // The daily lists start at the first recorded day, not 180 days of empty bars.
        let from_first = |s: &Series| Series {
            start: *first,
            values: s.values[usize::try_from(first - s.start).unwrap_or(0)..].to_vec(),
        };
        json!({
            "first": date_of(*first),
            "latest": date_of(*last),
            "window": window,
            "window_with_mirrors": window_all,
            "kept_total": clean.sum(clean.start, *last).map(|x| x.0),
            "kept_total_with_mirrors": all.sum(all.start, *last).map(|x| x.0),
            "daily": from_first(clean).json(),
            "daily_with_mirrors": from_first(all).json(),
        })
    });

    // ---- GitHub: unique cloners and visitors (repository owner's token only)
    let github_json = if github {
        let mut kind = |key: &str, day_url: &str, week_url: &str, name: &str| {
            let d = parse(texts, day_url);
            status(
                &format!("github_{key}"),
                &format!("GitHub {name} per day"),
                day_url,
                &d,
            );
            let w = parse(texts, week_url);
            status(
                &format!("github_{key}_week"),
                &format!("GitHub {name} per week"),
                week_url,
                &w,
            );
            d.ok().map(|d| traffic(&d, w.as_ref().ok(), key, today))
        };
        let clones = kind("clones", GH_CLONES_DAY, GH_CLONES_WEEK, "clones");
        let views = kind("views", GH_VIEWS_DAY, GH_VIEWS_WEEK, "views");
        json!({"clones": clones, "views": views})
    } else {
        json!({"skipped": "no GitHub login: set GH_TOKEN, or sign in with `gh auth login` as the repository owner"})
    };
    json!({
        "v": PAYLOAD_VERSION,
        "kind": "admin",
        "rosfix": env!("CARGO_PKG_VERSION"),
        "generated": now,
        "period": days.map_or("all".to_string(), |d| format!("{d}d")),
        "sources": sources,
        "crates": crates.map(|mut c| {
            if let (Some(o), Some(s)) = (c.as_object_mut(), crates_json) {
                o.insert("series".into(), s);
            }
            c
        }),
        "pypi": pypi_json,
        "hf": {"models": models, "datasets": datasets},
        "github": github_json,
    })
}

/// The daily counts as CSV (`--export csv`): one row per day, an empty cell where the source
/// has no record for that day or does not cover it.
pub fn csv(report: &Value) -> String {
    let mut rows: BTreeMap<String, [String; 7]> = BTreeMap::new();
    let mut put = |series: &Value, field: &str, col: usize| {
        for r in series.as_array().into_iter().flatten() {
            if let Some(d) = r["date"].as_str() {
                rows.entry(d.to_string()).or_default()[col] =
                    r[field].as_u64().map_or(String::new(), |n| n.to_string());
            }
        }
    };
    put(&report["crates"]["series"]["daily"], "downloads", 0);
    put(&report["pypi"]["daily"], "downloads", 1);
    put(&report["pypi"]["daily_with_mirrors"], "downloads", 2);
    put(&report["github"]["clones"]["daily"], "count", 3);
    put(&report["github"]["clones"]["daily"], "uniques", 4);
    put(&report["github"]["views"]["daily"], "count", 5);
    put(&report["github"]["views"]["daily"], "uniques", 6);
    let mut out = String::from(
        "date,crates_io,pypi_without_mirrors,pypi_with_mirrors,\
         github_clones,github_unique_cloners,github_views,github_unique_visitors\n",
    );
    for (d, cols) in rows {
        out += &format!("{d},{}\n", cols.join(","));
    }
    out
}

/// A short text summary for the terminal.
pub fn summary(report: &Value) -> String {
    let n = |v: &Value| {
        v.as_u64()
            .map_or("not available".to_string(), |x| x.to_string())
    };
    let period = report["period"].as_str().unwrap_or("all");
    let label = if period == "all" {
        "all time".to_string()
    } else {
        format!("last {}", period.replace('d', " days"))
    };
    let mut out = format!("rosfix download events ({label}; downloads, not users)\n");
    let c = &report["crates"];
    if c.is_null() {
        out += "  crates.io: not available\n";
    } else if period == "all" {
        out += &format!("  crates.io: {} (all versions, all time)\n", n(&c["total"]));
    } else {
        out += &format!("  crates.io: {}\n", n(&c["series"]["window"]["downloads"]));
    }
    let p = &report["pypi"];
    if p.is_null() {
        out += "  PyPI: not available\n";
    } else if period == "all" {
        out += &format!(
            "  PyPI: {} without mirrors, {} with mirrors (since {}, the days pypistats keeps)\n",
            n(&p["kept_total"]),
            n(&p["kept_total_with_mirrors"]),
            p["first"].as_str().unwrap_or("?")
        );
    } else {
        out += &format!(
            "  PyPI: {} without mirrors, {} with mirrors (up to {})\n",
            n(&p["window"]["downloads"]),
            n(&p["window_with_mirrors"]["downloads"]),
            p["latest"].as_str().unwrap_or("?")
        );
    }
    for (kind, key) in [("model", "models"), ("dataset", "datasets")] {
        match report["hf"][key].as_array() {
            None => out += &format!("  Hugging Face {key}: not available\n"),
            Some(list) => {
                for m in list {
                    let v = match period {
                        "30d" => n(&m["downloads_30d"]),
                        "all" => n(&m["downloads_all_time"]),
                        _ => "not available for this period (last 30 days or all time only)"
                            .to_string(),
                    };
                    out += &format!(
                        "  Hugging Face {kind} {}: {v}\n",
                        m["id"].as_str().unwrap_or("?")
                    );
                }
            }
        }
    }
    let g = &report["github"];
    if let Some(why) = g["skipped"].as_str() {
        out += &format!("GitHub unique cloners and visitors: skipped ({why})\n");
    } else {
        out += "GitHub unique people (cloners and visitors of the repository, not rosfix users)\n";
        for (key, who) in [("clones", "cloners"), ("views", "visitors")] {
            let t = &g[key];
            if t.is_null() {
                out += &format!("  unique {who}: not available\n");
                continue;
            }
            let day = &t["latest_day"];
            let day = if day.is_null() {
                "no record".to_string()
            } else {
                format!(
                    "{} on {}{}",
                    n(&day["uniques"]),
                    day["date"].as_str().unwrap_or("?"),
                    if day["complete"] == true {
                        ""
                    } else {
                        " (so far)"
                    }
                )
            };
            let week = t["weekly"]
                .as_array()
                .and_then(|w| w.iter().rev().find(|w| w["complete"] == true))
                .map_or("no complete week yet".to_string(), |w| {
                    format!(
                        "{} in the week of {}",
                        n(&w["uniques"]),
                        w["week_start"].as_str().unwrap_or("?")
                    )
                });
            out += &format!(
                "  unique {who}: day {day}; week {week}; 14 days {}; month not available (GitHub keeps 14 days)\n",
                n(&t["uniques_14d"])
            );
        }
    }
    for s in report["sources"].as_array().into_iter().flatten() {
        if s["ok"] != true {
            out += &format!(
                "  failed: {} ({})\n",
                s["name"].as_str().unwrap_or("?"),
                s["error"].as_str().unwrap_or("?")
            );
        }
    }
    out
}

/// The console page with `data` (the report as JSON text) embedded.
pub fn page(data: &str) -> String {
    let embedded = data
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <meta name=\"color-scheme\" content=\"light dark\">\n\
         <title>rosfix creator console</title>\n<style>{}{ADMIN_STYLE}</style></head>\n<body>\n\
         <div id=\"app\" class=\"app\"><p class=\"loading\">Reading the download statistics</p></div>\n\
         <div id=\"tip\" class=\"tip\" role=\"tooltip\" hidden></div>\n\
         <script type=\"application/json\" id=\"rosfix-data\">{embedded}</script>\n\
         <script>{}{ADMIN_SCRIPT}</script>\n</body></html>\n",
        crate::dashboard::STYLE,
        crate::dashboard::HELPERS,
    )
}

const ADMIN_STYLE: &str = r#"
.badge { font: 12px/18px var(--mono); padding: 0 8px; border-radius: 4px; background: var(--accent-wash); color: var(--accent-ink); }
.def { font-size: 12px; line-height: 16px; color: var(--ink-3); margin-top: 4px; }
svg.bars rect { fill: var(--accent); }
svg.bars rect.gap { fill: var(--grid); }
svg.bars text { fill: var(--ink-3); font: 11px var(--mono); }
svg.bars .base { stroke: var(--hair); }
.notice { margin-top: 16px; padding: 12px 16px; border-radius: 8px; background: var(--raised); color: var(--ink-2); }
"#;

const ADMIN_SCRIPT: &str = r##"
const na = v => v === null || v === undefined;
const show = v => na(v) ? "not available" : fmt(v);
const plabel = p => p === "all" ? "all time" : `last ${parseInt(p, 10)} days`;
function growth(w) {
  if (!w || na(w.downloads) || na(w.previous)) return el("span", { class: "change" }, "no earlier period to compare");
  if (!w.previous) return el("span", { class: "change" }, `previous period: 0`);
  const g = 100 * (w.downloads - w.previous) / w.previous;
  return el("span", { class: "change " + (g >= 0 ? "better" : "worse") }, `${g >= 0 ? "+" : "−"}${Math.abs(g).toFixed(0)}% vs previous period (${fmt(w.previous)})`);
}
function kpi(label, value, def, extra) {
  return el("div", { class: "card stat" }, el("span", { class: "label" }, label),
    el("span", { class: "fig" }, show(value)), extra || null, el("span", { class: "def" }, def));
}
// Daily counts as bars; a day without a record is a pale stub, not a zero bar.
function bars(daily, W, f = "downloads", one = "download", many = "downloads") {
  const H = 160, L = 36, R = 8, T = 8, B = 24, n = daily.length;
  const max = Math.max(4, ...daily.map(d => d[f] || 0));
  const bw = (W - L - R) / n;
  const s = svg("svg", { class: "bars", width: W, height: H, viewBox: `0 0 ${W} ${H}`, role: "img",
    "aria-label": `Daily ${many} from ${n ? daily[0].date : ""} to ${n ? daily[n - 1].date : ""}` });
  s.append(svg("line", { class: "base", x1: L, x2: W - R, y1: H - B, y2: H - B }));
  s.append(svg("text", { x: L - 6, y: T + 8, "text-anchor": "end" }, String(max)));
  s.append(svg("text", { x: L - 6, y: H - B, "text-anchor": "end" }, "0"));
  daily.forEach((d, i) => {
    const h = na(d[f]) ? 2 : (H - T - B) * d[f] / max;
    const r = svg("rect", { x: L + i * bw + 0.5, y: H - B - h, width: Math.max(1, bw - 1), height: h, class: na(d[f]) ? "gap" : "" });
    r.addEventListener("pointermove", ev => showTip(ev.clientX, ev.clientY, d.date, [na(d[f]) ? "no record for this day" : count(d[f], one, many)]));
    r.addEventListener("pointerleave", hideTip);
    s.append(r);
  });
  if (n) {
    s.append(svg("text", { x: L, y: H - 6 }, daily[0].date));
    s.append(svg("text", { x: W - R, y: H - 6, "text-anchor": "end" }, daily[n - 1].date));
  }
  return s;
}
function barsBox(daily, ...unit) {
  const box = el("div", {});
  let last = 0;
  new ResizeObserver(es => {
    const w = Math.round(es[0].contentRect.width);
    if (w > 0 && w !== last) { last = w; box.replaceChildren(bars(daily, w, ...unit)); }
  }).observe(box);
  return box;
}
function cut(daily, p) {
  if (!daily || p === "all") return daily || [];
  return daily.slice(-parseInt(p, 10));
}

function render(d) {
  const p = d.period, c = d.crates, py = d.pypi, hf = d.hf || {}, gh = d.github || {};
  // GitHub's own unique counts: the latest day with a record, and the latest complete week.
  const lastWeek = t => t && t.weekly ? [...t.weekly].reverse().find(w => w.complete) : null;
  const ghDay = t => t && t.latest_day ? t.latest_day.uniques : null;
  const ghDayDef = t => !t ? "not available" : !t.latest_day ? "no record in the last 14 days"
    : `${t.latest_day.date}${t.latest_day.complete ? "" : ", so far today"}`;
  const ghWeek = t => { const w = lastWeek(t); return w ? w.uniques : null; };
  const ghWeekDef = t => { const w = lastWeek(t); return w ? `7 days from ${w.week_start}` : "no complete week in the 14 days yet"; };
  const seg = el("div", { class: "seg", role: "group", "aria-label": "Theme" });
  const drawSeg = () => seg.replaceChildren(...[["auto", "Match the system"], ["light", "Light"], ["dark", "Dark"]].map(([t, label]) =>
    el("button", { type: "button", "aria-pressed": getTheme() === t ? "true" : "false", "aria-label": label, title: label,
      onclick: () => { setTheme(t); drawSeg(); } }, icon(t === "auto" ? "auto" : t === "light" ? "sun" : "moon"))));
  drawSeg();
  const header = el("header", { class: "top" },
    el("div", { class: "wordmark" }, icon("mark", "glyph"), "rosfix", el("span", { class: "slash" }, "/"),
      el("span", { class: "ws" }, "creator console"), el("span", { class: "badge" }, plabel(p))), seg);
  const sections = [["overview", "Overview"], ["downloads", "Downloads"], ["github", "GitHub uniques"], ["versions", "Versions"], ["hf", "Hugging Face"], ["sources", "Sources"]];
  const nav = el("nav", { class: "tabs", "aria-label": "Sections" }, ...sections.map(([id, t]) => el("a", { href: "#" + id, "data-id": id }, t)));
  nav.addEventListener("click", ev => { const a = ev.target.closest("a"); if (!a) return; ev.preventDefault(); go(a.dataset.id); });

  // overview: one figure per channel, each with its source and definition
  const hfSum = (list, key) => list ? list.reduce((a, m) => na(a) || na(m[key]) ? null : a + m[key], 0) : null;
  const hfKey = p === "30d" ? "downloads_30d" : p === "all" ? "downloads_all_time" : null;
  const crateVal = !c ? null : p === "all" ? c.total : c.series && c.series.window ? c.series.window.downloads : null;
  const pyVal = !py ? null : p === "all" ? py.kept_total : py.window.downloads;
  const pyAll = !py ? null : p === "all" ? py.kept_total_with_mirrors : py.window_with_mirrors.downloads;
  const overview = el("section", { id: "overview" },
    el("h1", {}, "Downloads of rosfix"),
    el("p", { class: "sec", style: "margin-top:4px;max-width:720px" }, "Download events counted by each package index, " + plabel(p) +
      ". A download is not an installation or a person, and the channels overlap, so they are not added together."),
    el("div", { class: "stats" },
      kpi("crates.io", crateVal, p === "all" ? "All versions, all time (crates.io crate total)" : `Sum of daily downloads, ${plabel(p)} (crates.io keeps 90 days)`,
        p === "all" ? null : growth(c && c.series && c.series.window)),
      kpi("PyPI, without mirrors", pyVal, p === "all" ? `Since ${py ? py.first : "?"}: pypistats keeps about 180 days` : `Sum of daily downloads up to ${py ? py.latest : "?"}, mirrors excluded (pypistats)`,
        p === "all" ? null : growth(py && py.window)),
      kpi("PyPI, with mirrors", pyAll, "The same with mirror downloads, which re-download every release"),
      kpi("Hugging Face", hfKey ? hfSum([...(hf.models || []), ...(hf.datasets || [])], hfKey) : null,
        hfKey ? `Models and datasets, ${plabel(p)}` : "Hugging Face reports only the last 30 days and all time")),
    el("h2", { style: "margin-top:32px" }, "Unique people on GitHub"),
    el("p", { class: "sec", style: "margin-top:4px;max-width:720px" }, "Distinct accounts or machines that cloned or viewed the repository, counted by GitHub. " +
      "CI jobs clone too, and people who install from crates.io or PyPI never appear here. GitHub keeps 14 days, so there is no monthly figure."),
    gh.skipped ? el("div", { class: "notice" }, "Skipped: " + gh.skipped)
      : el("div", { class: "stats" },
          kpi("Unique cloners, one day", ghDay(gh.clones), ghDayDef(gh.clones)),
          kpi("Unique cloners, one week", ghWeek(gh.clones), ghWeekDef(gh.clones)),
          kpi("Unique cloners, 14 days", gh.clones ? gh.clones.uniques_14d : null, gh.clones ? `${fmt(gh.clones.count_14d)} clones in all` : "not available"),
          kpi("Unique visitors, 14 days", gh.views ? gh.views.uniques_14d : null, gh.views ? `${fmt(gh.views.count_14d)} page views in all` : "not available")),
    el("div", { class: "notice" }, "rosfix sends no telemetry, so installations, active use and retention are not measured. Monthly unique users need opt-in telemetry."));

  // downloads: daily bars per channel
  const card = (title, daily, def) => el("div", { class: "card pad", style: "margin-top:12px" },
    el("div", { class: "chart-head" }, el("h3", {}, title), el("span", { class: "muted" }, def)),
    daily && daily.length ? barsBox(daily) : el("div", { class: "empty" }, "No daily data from this source"));
  const downloads = el("section", { id: "downloads" }, el("div", { class: "head" }, el("h2", {}, "Daily downloads"),
      el("span", { class: "muted" }, "Pale stubs are days the source has no record for")),
    card("crates.io", c && c.series ? cut(c.series.daily, p) : null, "all versions"),
    card("PyPI, without mirrors", py ? cut(py.daily, p) : null, py ? `up to ${py.latest}` : ""),
    card("PyPI, with mirrors", py ? cut(py.daily_with_mirrors, p) : null, ""));

  // GitHub: unique cloners and visitors per day (14 days) and per week
  const ghCard = (title, t, one, many) => el("div", { class: "card pad", style: "margin-top:12px" },
    el("div", { class: "chart-head" }, el("h3", {}, title), el("span", { class: "muted" }, "per day, the 14 days GitHub keeps")),
    t ? barsBox(t.daily, "uniques", one, many) : el("div", { class: "empty" }, "Not available"));
  const weeks = [...((gh.clones && gh.clones.weekly) || [])].map(w => [w.week_start, w, ((gh.views && gh.views.weekly) || []).find(v => v.week_start === w.week_start)]);
  const github = el("section", { id: "github" }, el("div", { class: "head" }, el("h2", {}, "Unique cloners and visitors"),
      el("span", { class: "muted" }, "GitHub repository traffic, owner only")),
    gh.skipped ? el("div", { class: "card empty" }, "Skipped: " + gh.skipped) : [
      ghCard("Unique cloners", gh.clones, "unique cloner", "unique cloners"),
      ghCard("Unique visitors", gh.views, "unique visitor", "unique visitors"),
      el("div", { class: "card scroll", style: "margin-top:12px" }, weeks.length ? el("table", {},
        el("tr", {}, el("th", {}, "Week from"), el("th", { class: "r" }, "Clones"), el("th", { class: "r" }, "Unique cloners"),
          el("th", { class: "r" }, "Views"), el("th", { class: "r" }, "Unique visitors"), el("th", {}, "")),
        ...weeks.map(([start, w, v]) => el("tr", {}, el("td", {}, start), el("td", { class: "r" }, fmt(w.count)), el("td", { class: "r" }, fmt(w.uniques)),
          el("td", { class: "r" }, v ? fmt(v.count) : "-"), el("td", { class: "r" }, v ? fmt(v.uniques) : "-"),
          el("td", { class: "muted" }, w.complete ? "" : "partial: only the days inside GitHub's 14, or still running"))))
        : el("div", { class: "empty" }, "No weekly data"))]);

  // versions: crates.io per version (PyPI per-version counts are not in pypistats' API)
  const vs = c ? c.versions : [];
  const vtotal = vs.reduce((a, v) => a + (v.downloads || 0), 0);
  const versions = el("section", { id: "versions" }, el("div", { class: "head" }, el("h2", {}, "Versions on crates.io"),
      el("span", { class: "muted" }, c ? `latest ${c.latest}; all-time downloads per version` : "")),
    vs.length ? el("div", { class: "card scroll" }, el("table", {},
      el("tr", {}, el("th", {}, "Version"), el("th", {}, "Published"), el("th", { class: "r" }, "Downloads"), el("th", { class: "r" }, "Share")),
      ...vs.map(v => el("tr", {}, el("td", { class: "mono" }, v.version + (v.yanked ? " (yanked)" : "")), el("td", {}, v.published || "-"),
        el("td", { class: "r" }, fmt(v.downloads)), el("td", { class: "r" }, vtotal ? (100 * v.downloads / vtotal).toFixed(1) + "%" : "-")))))
      : el("div", { class: "card empty" }, "crates.io versions not available"),
    el("p", { class: "def", style: "margin-top:8px" }, "PyPI downloads per version are not available from pypistats.org."));

  // Hugging Face repositories
  const hfTable = (title, list) => el("div", { class: "card scroll", style: "margin-top:12px" },
    list ? el("table", {}, el("tr", {}, el("th", {}, title), el("th", {}, "Updated"), el("th", { class: "r" }, "Last 30 days"), el("th", { class: "r" }, "All time")),
      ...(list.length ? list : [{ id: "none", downloads_30d: null, downloads_all_time: null }]).map(m =>
        el("tr", {}, el("td", { class: "mono" }, m.id), el("td", {}, m.last_modified || "-"), el("td", { class: "r" }, show(m.downloads_30d)), el("td", { class: "r" }, show(m.downloads_all_time)))))
      : el("div", { class: "empty" }, `${title}: not available`));
  const hfSec = el("section", { id: "hf" }, el("div", { class: "head" }, el("h2", {}, "Hugging Face"),
      el("span", { class: "muted" }, "Counted by Hugging Face per repository")),
    hfTable("Models", hf.models), hfTable("Datasets", hf.datasets));

  // sources: what was asked, and whether it answered
  const sources = el("section", { id: "sources" }, el("div", { class: "head" }, el("h2", {}, "Sources"),
      el("span", { class: "muted" }, `Fetched ${date(d.generated)}`)),
    el("div", { class: "card scroll" }, el("table", {},
      el("tr", {}, el("th", {}, "Source"), el("th", {}, "State"), el("th", {}, "URL")),
      ...d.sources.map(s => el("tr", {}, el("td", {}, s.name),
        el("td", { class: s.ok ? "good-c" : "crit-c" }, s.ok ? "answered" : "failed: " + (s.error || "")),
        el("td", { class: "mono" }, s.url))))));

  const foot = el("footer", {}, el("div", {}, `Generated by rosfix ${d.rosfix} on ${date(d.generated)} from public statistics`),
    el("div", {}, "This page is a file on your computer. It makes no network requests"));
  app.replaceChildren(header, nav, el("main", {}, overview, downloads, github, versions, hfSec, sources), foot);
}
function go(id) { document.getElementById(id).scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" }); }

load().then(d => {
  if (!d || d.kind !== "admin") throw new Error("this page has no console data");
  if (d.v !== 1) throw new Error(`this data has format ${d.v}, newer than this page`);
  render(d);
}).catch(e => {
  app.replaceChildren(el("div", { class: "error-box" }, el("h1", {}, "rosfix creator console"), el("p", {}, "The data could not be read: " + e.message)));
});
"##;

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 86_400;

    fn texts() -> BTreeMap<String, String> {
        let mut t = BTreeMap::new();
        t.insert(
            CRATE_URL.into(),
            r#"{"crate":{"downloads":153,"recent_downloads":44,"max_version":"0.2.8"},
                "versions":[{"id":2,"num":"0.2.8","downloads":9,"created_at":"2026-12-08T05:00:00Z","yanked":false},
                            {"id":1,"num":"0.2.7","downloads":3,"created_at":"2026-12-08T04:00:00Z","yanked":false}]}"#
                .into(),
        );
        t.insert(
            CRATE_DAILY_URL.into(),
            r#"{"version_downloads":[{"version":2,"downloads":5,"date":"2026-12-08"},
                                     {"version":1,"downloads":2,"date":"2026-12-08"},
                                     {"version":1,"downloads":1,"date":"2026-12-01"}],
                "meta":{"extra_downloads":[{"date":"2026-12-02","downloads":4}]}}"#
                .into(),
        );
        t.insert(
            PYPI_URL.into(),
            r#"{"data":[{"category":"without_mirrors","date":"2026-12-06","downloads":10},
                        {"category":"without_mirrors","date":"2026-12-08","downloads":30},
                        {"category":"with_mirrors","date":"2026-12-06","downloads":50},
                        {"category":"with_mirrors","date":"2026-12-07","downloads":40},
                        {"category":"with_mirrors","date":"2026-12-08","downloads":60}]}"#
                .into(),
        );
        t.insert(
            HF_DATASETS_URL.into(),
            r#"[{"id":"SohamW11/rosfix-knowledge-packs","downloads":68,"downloadsAllTime":70,"lastModified":"2026-11-24T07:56:30.000Z"}]"#
                .into(),
        );
        t
    }

    fn now() -> u64 {
        u64::try_from(day_number("2026-12-08").unwrap()).unwrap() * DAY + 3600
    }

    #[test]
    fn dates_round_trip() {
        for d in ["1970-01-01", "2000-02-29", "2026-12-08", "2027-03-01"] {
            assert_eq!(date_of(day_number(d).unwrap()), d);
        }
        assert_eq!(day_number("2026-13-01"), None);
        assert_eq!(day_number("bad"), None);
    }

    #[test]
    fn crates_counts_sum_versions_and_extra_downloads_by_day() {
        let r = report(&texts(), &[], Some(7), now(), false);
        let w = &r["crates"]["series"]["window"];
        // 2026-12-02 .. 2026-12-08: 4 (extra) + 7 (two versions); 12-01 is outside.
        assert_eq!(w["downloads"], 11);
        assert_eq!(w["missing_days"], 5);
        // The previous 7 days are inside the 90 days crates.io keeps: 1 download on 12-01.
        assert_eq!(w["previous"], 1);
        assert_eq!(r["crates"]["total"], 153);
        assert_eq!(r["crates"]["versions"][0]["published"], "2026-12-08");
    }

    #[test]
    fn missing_days_and_uncovered_periods_are_not_zero() {
        let r = report(&texts(), &[], Some(7), now(), false);
        let p = &r["pypi"];
        // pypistats has no without-mirrors record for 12-07: a gap, not a zero.
        let daily = p["daily"].as_array().unwrap();
        assert_eq!(daily.len(), 3);
        assert!(daily[1]["downloads"].is_null());
        // The last 7 days are inside the 180 days pypistats keeps: the recorded days are
        // summed and the 5 days without a record are counted as missing.
        assert_eq!(p["window"]["downloads"], 40);
        assert_eq!(p["window"]["missing_days"], 5);
        assert_eq!(p["first"], "2026-12-06");
        assert_eq!(p["kept_total"], 40);
        assert_eq!(p["kept_total_with_mirrors"], 150);
        // crates.io covers 90 days, so 30 is known and its previous 30 too, but not 90's.
        let r90 = report(&texts(), &[], Some(90), now(), false);
        assert_eq!(r90["crates"]["series"]["window"]["downloads"], 12);
        assert!(r90["crates"]["series"]["window"]["previous"].is_null());
    }

    #[test]
    fn a_failed_source_is_reported_and_left_out() {
        let mut t = texts();
        t.remove(HF_MODELS_URL);
        let errs = vec![format!("{HF_MODELS_URL}: timed out")];
        let r = report(&t, &errs, None, now(), false);
        assert!(r["hf"]["models"].is_null());
        assert_eq!(r["hf"]["datasets"][0]["downloads_all_time"], 70);
        let failed: Vec<&Value> = r["sources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|s| s["ok"] != true)
            .collect();
        assert_eq!(failed.len(), 1);
        assert!(failed[0]["error"].as_str().unwrap().contains("timed out"));
        let text = summary(&r);
        assert!(
            text.contains("Hugging Face models: not available"),
            "{text}"
        );
        assert!(text.contains("failed: Hugging Face models"), "{text}");
        assert!(
            text.contains("crates.io: 153 (all versions, all time)"),
            "{text}"
        );
    }

    #[test]
    fn csv_has_one_row_per_day_with_empty_gaps() {
        let r = report(&texts(), &[], None, now(), false);
        let csv = csv(&r);
        assert!(csv.starts_with(
            "date,crates_io,pypi_without_mirrors,pypi_with_mirrors,\
             github_clones,github_unique_cloners,github_views,github_unique_visitors\n"
        ));
        assert!(csv.contains("\n2026-12-07,,,40,,,,\n"), "{csv}");
        assert!(csv.contains("\n2026-12-08,7,30,60,,,,\n"), "{csv}");
        let g = csv_with_github();
        assert!(g.contains("\n2026-12-07,,,40,12,5,,\n"), "{g}");
    }

    fn github_texts() -> BTreeMap<String, String> {
        let mut t = texts();
        // 2026-12-08 is a Tuesday; GitHub's weeks start on Monday.
        t.insert(
            GH_CLONES_DAY.into(),
            r#"{"count":20,"uniques":7,"clones":[
                {"timestamp":"2026-12-01T00:00:00Z","count":8,"uniques":3},
                {"timestamp":"2026-12-07T00:00:00Z","count":12,"uniques":5}]}"#
                .into(),
        );
        t.insert(
            GH_CLONES_WEEK.into(),
            r#"{"count":20,"uniques":7,"clones":[
                {"timestamp":"2026-11-23T00:00:00Z","count":0,"uniques":0},
                {"timestamp":"2026-11-30T00:00:00Z","count":8,"uniques":3},
                {"timestamp":"2026-12-07T00:00:00Z","count":12,"uniques":5}]}"#
                .into(),
        );
        t
    }

    fn csv_with_github() -> String {
        csv(&report(&github_texts(), &[], None, now(), true))
    }

    #[test]
    fn github_uniques_by_day_and_week() {
        let errs = vec![format!("{GH_VIEWS_DAY}: http status: 403")];
        let r = report(&github_texts(), &errs, Some(30), now(), true);
        let c = &r["github"]["clones"];
        assert_eq!(c["uniques_14d"], 7);
        assert_eq!(c["latest_day"]["date"], "2026-12-07");
        assert_eq!(c["latest_day"]["uniques"], 5);
        assert_eq!(c["latest_day"]["complete"], true);
        // 14 days, gaps as null.
        let daily = c["daily"].as_array().unwrap();
        assert_eq!(daily.len(), 14);
        assert_eq!(daily[0]["date"], "2026-11-25");
        assert!(daily[1]["uniques"].is_null());
        // Only the week of 11-30 lies inside the 14 days and has ended.
        let w = c["weekly"].as_array().unwrap();
        let complete: Vec<&Value> = w.iter().filter(|w| w["complete"] == true).collect();
        assert_eq!(complete.len(), 1);
        assert_eq!(complete[0]["week_start"], "2026-11-30");
        // Views failed: not available, and the failure is listed.
        assert!(r["github"]["views"].is_null());
        let text = summary(&r);
        assert!(
            text.contains(
                "unique cloners: day 5 on 2026-12-07; week 3 in the week of 2026-11-30; 14 days 7"
            ),
            "{text}"
        );
        assert!(text.contains("unique visitors: not available"), "{text}");
        assert!(
            text.contains("failed: GitHub views per day (") && text.contains("403"),
            "{text}"
        );
    }

    #[test]
    fn without_a_token_github_is_skipped_not_failed() {
        let r = report(&texts(), &[], Some(7), now(), false);
        assert!(r["github"]["skipped"].is_string());
        let text = summary(&r);
        assert!(
            text.contains("GitHub unique cloners and visitors: skipped"),
            "{text}"
        );
        assert!(!text.contains("failed: GitHub"), "{text}");
    }

    #[test]
    fn the_token_goes_only_to_the_traffic_urls() {
        use crate::assist::online::{bearer_for, Secret};
        let t = Secret("tok".into());
        for u in GH_URLS {
            assert!(u.starts_with(crate::assist::online::GITHUB_TRAFFIC));
            assert_eq!(bearer_for(u, Some(&t)), Some("tok"));
            assert!(crate::assist::online::allowed(u, None));
        }
        for u in URLS {
            assert_eq!(bearer_for(u, Some(&t)), None, "{u}");
        }
        assert_eq!(
            bearer_for(
                "https://api.github.com/repos/SohamWalam11/RosFix/traffic/../../user",
                Some(&t)
            ),
            None
        );
        assert_eq!(bearer_for("https://api.github.com/user", Some(&t)), None);
        assert_eq!(format!("{t:?}"), "Secret(..)");
    }

    #[test]
    fn page_embeds_the_data_and_makes_no_requests() {
        let p = page(r#"{"m":"</script>"}"#);
        assert!(p.contains("\\u003c/script\\u003e"));
        assert!(!p.contains("https://"));
        assert!(!p.contains("src="));
    }

    #[test]
    fn helper_allowlist_accepts_exactly_these_urls() {
        use crate::assist::online::allowed;
        for u in URLS {
            assert!(allowed(u, None), "{u}");
        }
        assert!(!allowed("https://crates.io/api/v1/crates/serde", None));
        assert!(!allowed(
            "https://pypistats.org/api/packages/numpy/overall",
            None
        ));
        assert!(!allowed(
            "https://huggingface.co/api/models?author=someone",
            None
        ));
        assert!(!allowed("https://crates.io/api/v1/me", None));
    }
}
