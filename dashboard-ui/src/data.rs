//! The page's data: embedded by `rosfix dashboard` as `<script id="rosfix-data">`, or carried
//! in the address after `#` as `v1=<base64url(zlib(JSON))>` on the hosted copy. A fragment is
//! never sent to a server, and reading it makes no request.

use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub const FORMAT: u32 = 1;

/// Where the data came from: decides the footer's privacy note.
#[derive(Clone, Copy, PartialEq)]
pub enum Source {
    Embedded,
    Address,
}

/// The raw JSON and its source, or `None` when the page carries no data (the template).
pub fn load() -> Result<Option<(Value, Source)>, String> {
    let doc = web_sys::window()
        .and_then(|w| w.document())
        .ok_or("no document")?;
    if let Some(el) = doc.get_element_by_id("rosfix-data") {
        let text = el.text_content().unwrap_or_default();
        let v = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        return Ok(Some((v, Source::Embedded)));
    }
    let hash = web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .unwrap_or_default();
    let Some(code) = hash.strip_prefix("#v1=") else {
        return Ok(None);
    };
    let bytes = base64url(code).ok_or("the address after # is not valid data")?;
    let json = miniz_oxide::inflate::decompress_to_vec_zlib(&bytes)
        .map_err(|_| "the address after # is cut short or changed".to_string())?;
    let v = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
    Ok(Some((v, Source::Address)))
}

fn base64url(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'-' | b'+' => Some(62),
        b'_' | b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| *c != b'=') {
        acc = (acc << 6) | val(c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

// ---- the user dashboard (`rosfix dashboard`)

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Dashboard {
    pub v: u32,
    pub rosfix: String,
    pub generated: u64,
    pub period: String,
    pub scan: Scan,
    pub history: History,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Scan {
    pub workspace: String,
    pub distro: Option<String>,
    pub errors: u64,
    pub warnings: u64,
    pub notes: u64,
    pub fixable: u64,
    pub packages: u64,
    pub files: u64,
    pub launch_graphs: u64,
    pub node_instances: u64,
    pub rules: BTreeMap<String, u64>,
    pub findings: Vec<Finding>,
    pub findings_total: u64,
    pub agents: Vec<Agent>,
}

#[derive(Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Finding {
    pub file: String,
    pub line: u64,
    pub rule: String,
    pub severity: String,
    pub message: String,
    pub help: Option<String>,
    pub fix: Option<String>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Agent {
    pub id: String,
    pub title: String,
    pub state: String,
    pub findings: BTreeMap<String, u64>,
    pub checked: Vec<String>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct History {
    pub runs_total: u64,
    pub first: Option<u64>,
    pub workspaces: u64,
    pub fixes_written: u64,
    pub duration: Option<Duration>,
    pub commands: Vec<Command>,
    pub runs: Vec<Run>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Duration {
    pub runs: u64,
    pub avg_ms: u64,
    pub min_ms: u64,
    pub max_ms: u64,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Command {
    pub name: String,
    pub count: u64,
    pub last: u64,
}

#[derive(Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Run {
    pub ts: u64,
    pub command: String,
    pub errors: u64,
    pub warnings: u64,
    pub notes: u64,
    pub fixes: u64,
    pub rules: BTreeMap<String, u64>,
    pub ms: Option<u64>,
}

impl Run {
    pub fn total(&self) -> u64 {
        self.errors + self.warnings + self.notes
    }
}

impl Scan {
    pub fn total(&self) -> u64 {
        self.errors + self.warnings + self.notes
    }
}
