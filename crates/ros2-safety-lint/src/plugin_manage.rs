//! Using plugins: `rosfix plugin add` (fetch a plugin, put it in `tools/`, add a pinned
//! `[[plugins]]` entry), `rosfix plugin pin` (record hashes), and `rosfix plugin search`
//! (the plugin catalog, `plugins/index.toml` in the rosfix repository).
//!
//! Downloads run in rosfix's separate download helper (the one `--online` and
//! `rosfix model pull` use), over HTTPS only.

use std::path::{Path, PathBuf};

/// The catalog rosfix searches; `ROSFIX_PLUGIN_INDEX` overrides it with a file path or URL.
pub const INDEX_URL: &str =
    "https://raw.githubusercontent.com/SohamWalam11/RosFix/main/plugins/index.toml";
/// Plugins larger than this are refused (componentize-py components are about 19 MiB).
#[cfg(feature = "plugins")]
const MAX_PLUGIN_BYTES: u64 = 64 * 1024 * 1024;

/// One catalog entry.
#[derive(Debug, Clone, serde::Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IndexEntry {
    pub name: String,
    pub description: String,
    /// Where to get it: `github:owner/repo@tag/asset`, an `https://` URL, or a path.
    pub source: String,
    /// Expected hash; when absent, the hash of what was downloaded is pinned.
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub kinds: Vec<String>,
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    /// The file is published with a GitHub build attestation (`actions/attest-build-provenance`);
    /// `add` and `update` then require `gh attestation verify` to pass.
    #[serde(default)]
    pub attested: bool,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Index {
    #[serde(default)]
    plugin: Vec<IndexEntry>,
}

pub fn parse_index(text: &str) -> Result<Vec<IndexEntry>, String> {
    let index: Index = toml::from_str(text).map_err(|e| format!("plugin index: {e}"))?;
    Ok(index.plugin)
}

/// Fetches the catalog (or reads `ROSFIX_PLUGIN_INDEX`).
#[cfg(feature = "plugins")]
pub fn load_index() -> Result<Vec<IndexEntry>, String> {
    let source = std::env::var("ROSFIX_PLUGIN_INDEX").unwrap_or_else(|_| INDEX_URL.into());
    let text = if source.starts_with("https://") {
        fetch_text(&source)?
    } else {
        std::fs::read_to_string(&source).map_err(|e| format!("{source}: {e}"))?
    };
    parse_index(&text)
}

/// Catalog entries whose name or description contains every word of `query`.
pub fn search<'a>(index: &'a [IndexEntry], query: &str) -> Vec<&'a IndexEntry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    index
        .iter()
        .filter(|e| {
            let hay = format!("{} {}", e.name, e.description).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .collect()
}

/// Where a plugin comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A file on disk.
    Path(PathBuf),
    /// An HTTPS URL.
    Url(String),
}

/// Parses a source: `github:owner/repo@tag/asset` (`tag` may be `latest`), an `https://`
/// URL, or a path. Anything else is `None` (a catalog name).
pub fn parse_source(s: &str) -> Result<Option<Source>, String> {
    if let Some(rest) = s.strip_prefix("github:") {
        let bad = || {
            format!(
                "`{s}`: expected github:OWNER/REPO@TAG/ASSET, such as github:me/rules@v1.0/check.wasm"
            )
        };
        let (repo, rest) = rest.split_once('@').ok_or_else(bad)?;
        let (tag, asset) = rest.split_once('/').ok_or_else(bad)?;
        let ok = |p: &str| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                && p != ".."
        };
        let (owner, name) = repo.split_once('/').ok_or_else(bad)?;
        if ![owner, name, tag, asset].iter().all(|p| ok(p)) {
            return Err(bad());
        }
        let url = if tag == "latest" {
            format!("https://github.com/{owner}/{name}/releases/latest/download/{asset}")
        } else {
            format!("https://github.com/{owner}/{name}/releases/download/{tag}/{asset}")
        };
        return Ok(Some(Source::Url(url)));
    }
    if s.starts_with("https://") {
        return Ok(Some(Source::Url(s.to_string())));
    }
    if s.starts_with("http://") {
        return Err("plugins are only downloaded over https".into());
    }
    let p = Path::new(s);
    if p.exists()
        || s.contains('/')
        || s.contains('\\')
        || s.ends_with(".wasm")
        || s.ends_with(".py")
    {
        return Ok(Some(Source::Path(p.to_path_buf())));
    }
    Ok(None)
}

/// The file name a source is stored under in `tools/`.
#[cfg(feature = "plugins")]
fn file_name(source: &Source) -> Result<String, String> {
    let name = match source {
        Source::Path(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()),
        Source::Url(u) => u
            .split(['?', '#'])
            .next()
            .and_then(|u| u.rsplit('/').next())
            .map(str::to_owned),
    }
    .filter(|n| !n.is_empty())
    .ok_or("the source names no file")?;
    if !(name.ends_with(".wasm") || name.ends_with(".py")) {
        return Err(format!("`{name}` is not a .wasm module or a .py rule file"));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!(
            "`{name}`: rename the file to A-Z, a-z, 0-9, `-`, `_`, `.`"
        ));
    }
    Ok(name)
}

/// What `rosfix plugin add` did.
#[derive(Debug)]
pub struct Added {
    pub name: String,
    pub path: String,
    pub sha256: String,
    /// Notes for the user (a `.py` needing the runtime, an unpinned catalog entry).
    pub notes: Vec<String>,
}

/// Adds a plugin to the workspace at `root`: puts the file under `tools/` (a path already
/// inside the workspace is referenced where it is), and appends a `[[plugins]]` entry
/// pinned to its SHA-256 to rosfix.toml (created if missing), keeping existing comments.
/// A source as given (a path, URL, `github:` source) or, failing that, a catalog name
/// resolved to its entry.
#[cfg(feature = "plugins")]
fn resolve(source: &str) -> Result<(Source, Option<IndexEntry>), String> {
    match parse_source(source)? {
        Some(s) => Ok((s, None)),
        None => {
            let index = load_index()?;
            let e = index
                .into_iter()
                .find(|e| e.name == source)
                .ok_or_else(|| {
                    format!("`{source}` is not a file, URL, github: source or catalog plugin (try `rosfix plugin search`)")
                })?;
            let s = parse_source(&e.source)?
                .ok_or_else(|| format!("catalog entry `{}` has an unusable source", e.name))?;
            Ok((s, Some(e)))
        }
    }
}

/// The bytes of a URL source, downloaded next to the workspace and then removed.
#[cfg(feature = "plugins")]
fn fetch(root_abs: &Path, url: &str, file: &str) -> Result<Vec<u8>, String> {
    let tmp = root_abs.join(format!(".rosfix-download-{file}.part"));
    download(url, &tmp, MAX_PLUGIN_BYTES)?;
    let bytes = std::fs::read(&tmp).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&tmp);
    bytes
}

/// `owner/repo` of a GitHub release download URL.
pub fn github_repo(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut parts = rest.splitn(3, '/');
    let (owner, repo, tail) = (parts.next()?, parts.next()?, parts.next()?);
    tail.starts_with("releases/")
        .then(|| format!("{owner}/{repo}"))
}

/// Checks the GitHub build attestation of `bytes` (a release asset of `repo`) with the
/// GitHub CLI, which verifies the Sigstore signature and that `repo`'s workflow built it.
#[cfg(feature = "plugins")]
fn verify_attestation(root_abs: &Path, file: &str, bytes: &[u8], repo: &str) -> Result<(), String> {
    let tmp = root_abs.join(format!(".rosfix-verify-{file}"));
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let out = std::process::Command::new("gh")
        .args(["attestation", "verify"])
        .arg(&tmp)
        .args(["--repo", repo])
        .output();
    let _ = std::fs::remove_file(&tmp);
    let out = out.map_err(|e| {
        format!("verifying the attestation needs the GitHub CLI (`gh`, logged in): {e}")
    })?;
    if out.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    Err(format!(
        "`gh attestation verify` refused {file} as a build of {repo}: {last}"
    ))
}

/// Verifies a download when asked to, or when its catalog entry is attested.
#[cfg(feature = "plugins")]
fn maybe_verify(
    root_abs: &Path,
    url: &str,
    file: &str,
    bytes: &[u8],
    entry: Option<&IndexEntry>,
    verify: bool,
) -> Result<bool, String> {
    if !(verify || entry.is_some_and(|e| e.attested)) {
        return Ok(false);
    }
    let repo = github_repo(url).ok_or_else(|| {
        format!("{url} is not a GitHub release asset, so it has no attestation to verify")
    })?;
    verify_attestation(root_abs, file, bytes, &repo)?;
    Ok(true)
}

/// Refuses bytes that disagree with the catalog's hash.
#[cfg(feature = "plugins")]
fn check_catalog_hash(entry: Option<&IndexEntry>, sha: &str) -> Result<(), String> {
    match entry.and_then(|e| e.sha256.as_deref()) {
        Some(expected) if !expected.eq_ignore_ascii_case(sha) => Err(format!(
            "the download has sha256 {sha}, but the catalog lists {expected}"
        )),
        _ => Ok(()),
    }
}

#[cfg(feature = "plugins")]
pub fn add(root: &Path, source: &str, name: Option<&str>, verify: bool) -> Result<Added, String> {
    let mut notes = Vec::new();
    let (src, entry) = resolve(source)?;
    let file = file_name(&src)?;
    let root_abs = std::path::absolute(root).map_err(|e| e.to_string())?;
    let (rel, bytes) = match &src {
        Source::Path(p) => {
            let abs = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let bytes = std::fs::read(&abs).map_err(|e| format!("{}: {e}", p.display()))?;
            match abs.strip_prefix(&root_abs) {
                Ok(inside) => (inside.to_string_lossy().replace('\\', "/"), bytes),
                Err(_) => (format!("tools/{file}"), bytes),
            }
        }
        Source::Url(u) => {
            let bytes = fetch(&root_abs, u, &file)?;
            if maybe_verify(&root_abs, u, &file, &bytes, entry.as_ref(), verify)
                .map_err(|e| format!("{e}; nothing was added"))?
            {
                notes.push(format!("verified the build attestation of {file}"));
            }
            (format!("tools/{file}"), bytes)
        }
    };
    if verify && matches!(src, Source::Path(_)) {
        return Err(
            "--verify checks GitHub release downloads; a local file has no attestation".into(),
        );
    }
    let sha = crate::plugin_kit::sha256_hex(&bytes);
    check_catalog_hash(entry.as_ref(), &sha).map_err(|e| format!("{e}; nothing was added"))?;
    if entry.as_ref().is_some_and(|e| e.sha256.is_none()) {
        notes.push(format!(
            "the catalog lists no hash for `{source}`; pinned what was downloaded ({})",
            &sha[..12]
        ));
    }
    if !(file.ends_with(".py") || bytes.starts_with(b"\0asm")) {
        return Err(format!("`{file}` is not a WebAssembly module"));
    }

    // Edit the configuration before writing the file, so a refused entry leaves nothing.
    let toml_path = root.join("rosfix.toml");
    let text = std::fs::read_to_string(&toml_path).unwrap_or_default();
    let plugin_name = name.map(str::to_owned).unwrap_or_else(|| {
        file.rsplit_once('.')
            .map_or(file.clone(), |(s, _)| s.to_owned())
    });
    let mut kinds = Vec::new();
    let mut include = Vec::new();
    if let Some(e) = &entry {
        kinds.clone_from(&e.kinds);
        include.clone_from(&e.include);
    }
    // Remote sources are recorded so `rosfix plugin update` can fetch them again.
    let recorded = matches!(src, Source::Url(_)).then_some(source);
    let new_text = add_entry(&text, &rel, name, &sha, &kinds, &include, recorded)?;
    // Validate the result as rosfix would load it.
    let raw: crate::config::RawConfig =
        toml::from_str(&new_text).map_err(|e| format!("rosfix.toml: {e}"))?;
    crate::config::Config::from_raw(raw, None)?;

    let dest = root.join(&rel);
    if !dest.exists() {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        std::fs::write(&dest, &bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
    } else if std::fs::read(&dest).ok().as_deref() != Some(&bytes[..]) {
        return Err(format!(
            "{rel} exists with different contents; remove it or pass another source"
        ));
    }
    std::fs::write(&toml_path, new_text).map_err(|e| format!("{}: {e}", toml_path.display()))?;
    if file.ends_with(".py") && crate::plugin_runtime::installed().is_err() {
        notes.push(
            "Python plugins need rosfix's Python runtime: run `rosfix plugin install-runtime` once"
                .into(),
        );
    }
    Ok(Added {
        name: plugin_name,
        path: rel,
        sha256: sha,
        notes,
    })
}

/// `text` (rosfix.toml) with a new `[[plugins]]` entry; refuses a second entry for the
/// same path.
#[cfg(feature = "plugins")]
fn add_entry(
    text: &str,
    path: &str,
    name: Option<&str>,
    sha: &str,
    kinds: &[String],
    include: &[String],
    source: Option<&str>,
) -> Result<String, String> {
    use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("rosfix.toml: {e}"))?;
    let plugins = doc
        .entry("plugins")
        .or_insert(Item::ArrayOfTables(ArrayOfTables::new()))
        .as_array_of_tables_mut()
        .ok_or("rosfix.toml: `plugins` is not a list of [[plugins]] tables")?;
    if plugins
        .iter()
        .any(|t| t.get("path").and_then(|p| p.as_str()) == Some(path))
    {
        return Err(format!("rosfix.toml already has a plugin at `{path}`"));
    }
    let mut t = Table::new();
    t["path"] = value(path);
    if let Some(n) = name {
        t["name"] = value(n);
    }
    t["sha256"] = value(sha);
    if let Some(s) = source {
        t["source"] = value(s);
    }
    let list = |v: &[String]| {
        let mut a = Array::new();
        for k in v {
            a.push(k.as_str());
        }
        value(a)
    };
    if !kinds.is_empty() {
        t["kinds"] = list(kinds);
    }
    if !include.is_empty() {
        t["include"] = list(include);
    }
    plugins.push(t);
    Ok(doc.to_string())
}

/// Sets `sha256` on the named plugins (all when `names` is empty) to the hash of their
/// file as it is now. Returns `(name, path, hash)` for each.
#[cfg(feature = "plugins")]
pub fn pin(root: &Path, names: &[String]) -> Result<Vec<(String, String, String)>, String> {
    use toml_edit::{DocumentMut, value};
    let toml_path = root.join("rosfix.toml");
    let text =
        std::fs::read_to_string(&toml_path).map_err(|e| format!("{}: {e}", toml_path.display()))?;
    let config = crate::config::Config::load_from_dir(root)?;
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("rosfix.toml: {e}"))?;
    let tables = doc
        .get_mut("plugins")
        .and_then(|p| p.as_array_of_tables_mut())
        .ok_or("rosfix.toml lists no [[plugins]]")?;
    let mut done = Vec::new();
    for (t, spec) in tables.iter_mut().zip(&config.plugins) {
        if !names.is_empty() && !names.contains(&spec.name) {
            continue;
        }
        let file = root.join(&spec.path);
        let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let sha = crate::plugin_kit::sha256_hex(&bytes);
        t["sha256"] = value(sha.as_str());
        done.push((spec.name.clone(), spec.path.clone(), sha));
    }
    if let Some(missing) = names.iter().find(|n| !done.iter().any(|d| &d.0 == *n)) {
        return Err(format!("no plugin named `{missing}` in rosfix.toml"));
    }
    std::fs::write(&toml_path, doc.to_string())
        .map_err(|e| format!("{}: {e}", toml_path.display()))?;
    Ok(done)
}

/// What `rosfix plugin update` found for one plugin.
#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    /// The source serves the file the workspace already has.
    Current,
    /// A different file: the old and new SHA-256 (written unless only checking).
    Changed { old: String, new: String },
    /// No `source` recorded (added from a local file, or by hand).
    NoSource,
}

/// Fetches each named plugin (all when `names` is empty) again from its recorded `source`.
/// A changed file replaces the old one and is pinned to its new hash, unless `check_only`.
#[cfg(feature = "plugins")]
pub fn update(
    root: &Path,
    names: &[String],
    check_only: bool,
    verify: bool,
) -> Result<Vec<(String, Update)>, String> {
    use toml_edit::{DocumentMut, value};
    let toml_path = root.join("rosfix.toml");
    let text =
        std::fs::read_to_string(&toml_path).map_err(|e| format!("{}: {e}", toml_path.display()))?;
    let config = crate::config::Config::load_from_dir(root)?;
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("rosfix.toml: {e}"))?;
    let tables = doc
        .get_mut("plugins")
        .and_then(|p| p.as_array_of_tables_mut())
        .ok_or("rosfix.toml lists no [[plugins]]")?;
    let root_abs = std::path::absolute(root).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    // Fetch everything first, so one failed download changes nothing.
    let mut writes = Vec::new();
    for (t, spec) in tables.iter_mut().zip(&config.plugins) {
        if !names.is_empty() && !names.contains(&spec.name) {
            continue;
        }
        let Some(source) = t.get("source").and_then(|s| s.as_str()).map(str::to_owned) else {
            out.push((spec.name.clone(), Update::NoSource));
            continue;
        };
        let (src, entry) = resolve(&source)?;
        let Source::Url(url) = &src else {
            out.push((spec.name.clone(), Update::NoSource));
            continue;
        };
        let file = file_name(&src)?;
        let bytes = fetch(&root_abs, url, &file).map_err(|e| format!("{}: {e}", spec.name))?;
        let new = crate::plugin_kit::sha256_hex(&bytes);
        check_catalog_hash(entry.as_ref(), &new).map_err(|e| format!("{}: {e}", spec.name))?;
        maybe_verify(&root_abs, url, &file, &bytes, entry.as_ref(), verify)
            .map_err(|e| format!("{}: {e}", spec.name))?;
        let dest = root.join(&spec.path);
        let old = std::fs::read(&dest)
            .map(|b| crate::plugin_kit::sha256_hex(&b))
            .unwrap_or_default();
        if old == new {
            out.push((spec.name.clone(), Update::Current));
            continue;
        }
        if !check_only {
            t["sha256"] = value(new.as_str());
            writes.push((dest, bytes));
        }
        out.push((spec.name.clone(), Update::Changed { old, new }));
    }
    if let Some(missing) = names.iter().find(|n| !out.iter().any(|d| &d.0 == *n)) {
        return Err(format!("no plugin named `{missing}` in rosfix.toml"));
    }
    for (dest, bytes) in &writes {
        std::fs::write(dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
    }
    if !writes.is_empty() {
        std::fs::write(&toml_path, doc.to_string())
            .map_err(|e| format!("{}: {e}", toml_path.display()))?;
    }
    Ok(out)
}

/// Downloads `url` to `dest` through the download helper.
#[cfg(feature = "plugins")]
pub fn download(url: &str, dest: &Path, max_bytes: u64) -> Result<(), String> {
    use crate::assist::online::{FetchRequest, FileRequest, run_helper};
    let req = FetchRequest {
        files: vec![FileRequest {
            url: url.to_string(),
            dest: dest.to_path_buf(),
            max_bytes,
            user_url: true,
        }],
        ..Default::default()
    };
    let resp = run_helper(&req, std::time::Duration::from_secs(1800))?;
    match resp.files.get(url) {
        Some(r) if r.error.is_none() => Ok(()),
        Some(r) => Err(format!(
            "downloading {url}: {}",
            r.error.clone().unwrap_or_default()
        )),
        None => Err(format!("downloading {url}: {}", resp.errors.join("; "))),
    }
}

#[cfg(feature = "plugins")]
fn fetch_text(url: &str) -> Result<String, String> {
    use crate::assist::online::{FetchRequest, run_helper};
    let req = FetchRequest {
        texts: vec![url.to_string()],
        ..Default::default()
    };
    let resp = run_helper(&req, std::time::Duration::from_secs(60))?;
    resp.texts
        .get(url)
        .cloned()
        .ok_or_else(|| format!("fetching {url}: {}", resp.errors.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_parsed() {
        assert_eq!(
            parse_source("github:me/rules@v1.2/check.wasm").unwrap(),
            Some(Source::Url(
                "https://github.com/me/rules/releases/download/v1.2/check.wasm".into()
            ))
        );
        assert_eq!(
            parse_source("github:me/rules@latest/check.wasm").unwrap(),
            Some(Source::Url(
                "https://github.com/me/rules/releases/latest/download/check.wasm".into()
            ))
        );
        for bad in [
            "github:me/rules",
            "github:me@v1/x.wasm",
            "github:me/r@v1/../x",
            "http://x/y.wasm",
        ] {
            assert!(parse_source(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_source("no-hardcoded-ip").unwrap(), None);
        assert_eq!(
            parse_source("tools/x.wasm").unwrap(),
            Some(Source::Path("tools/x.wasm".into()))
        );
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn a_downloaded_plugin_is_named_after_the_url_path() {
        assert_eq!(
            file_name(&Source::Url("https://h/a/b.wasm?x=1".into())).unwrap(),
            "b.wasm"
        );
        assert!(file_name(&Source::Url("https://h/a/b.zip".into())).is_err());
    }

    #[test]
    fn the_catalog_parses_and_searches() {
        let text = r#"
[[plugin]]
name = "no-hardcoded-ip"
description = "Hard-coded IPv4 addresses in launch and parameter files"
source = "github:SohamWalam11/RosFix@latest/no-hardcoded-ip.wasm"
kinds = ["launch_py", "param_yaml"]

[[plugin]]
name = "topic-naming"
description = "Topic names are lowercase snake_case"
source = "github:SohamWalam11/RosFix@latest/topic-naming.wasm"
"#;
        let index = parse_index(text).unwrap();
        assert_eq!(index.len(), 2);
        let hits: Vec<_> = search(&index, "IPv4 LAUNCH")
            .iter()
            .map(|e| e.name.clone())
            .collect();
        assert_eq!(hits, ["no-hardcoded-ip"]);
        assert_eq!(search(&index, "").len(), 2);
        assert!(parse_index("[[plugin]]\nname = 1\n").is_err());
        // The catalog shipped in the repository parses and every source is usable.
        let shipped = parse_index(include_str!("../../../plugins/index.toml")).unwrap();
        assert!(!shipped.is_empty());
        for e in &shipped {
            assert!(
                matches!(parse_source(&e.source), Ok(Some(Source::Url(_)))),
                "{}",
                e.name
            );
        }
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn add_copies_pins_and_keeps_comments_and_pin_updates_hashes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("ws");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("rosfix.toml"),
            "# team settings\nfail_on = \"error\"\n",
        )
        .unwrap();
        let module = d.path().join("check-ip.wasm");
        std::fs::write(&module, b"\0asm\x01\0\0\0").unwrap();

        let added = add(&root, module.to_str().unwrap(), None, false).unwrap();
        assert_eq!(added.path, "tools/check-ip.wasm");
        assert_eq!(added.name, "check-ip");
        let text = std::fs::read_to_string(root.join("rosfix.toml")).unwrap();
        assert!(text.starts_with("# team settings\n"), "{text}");
        assert!(text.contains("path = \"tools/check-ip.wasm\""), "{text}");
        assert!(
            text.contains(&format!("sha256 = \"{}\"", added.sha256)),
            "{text}"
        );
        assert!(root.join("tools/check-ip.wasm").is_file());
        assert!(
            add(&root, module.to_str().unwrap(), None, false)
                .unwrap_err()
                .contains("already has a plugin")
        );

        // Not a module: refused before anything is written.
        let junk = d.path().join("junk.wasm");
        std::fs::write(&junk, b"hello").unwrap();
        assert!(add(&root, junk.to_str().unwrap(), None, false).is_err());
        // A local file has no attestation to verify.
        assert!(
            add(&root, module.to_str().unwrap(), Some("x"), true)
                .unwrap_err()
                .contains("no attestation")
        );
        assert!(!root.join("tools/junk.wasm").exists());

        std::fs::write(root.join("tools/check-ip.wasm"), b"\0asm\x01\0\0\0rebuilt").unwrap();
        let pinned = pin(&root, &[]).unwrap();
        assert_eq!(pinned.len(), 1);
        let text = std::fs::read_to_string(root.join("rosfix.toml")).unwrap();
        assert!(text.contains(&pinned[0].2) && !text.contains(&added.sha256));
        assert!(pin(&root, &["nope".into()]).is_err());
    }

    #[cfg(feature = "plugins")]
    #[test]
    fn remote_sources_are_recorded_and_local_ones_are_not_updated() {
        let text = add_entry(
            "",
            "tools/x.wasm",
            None,
            &"a".repeat(64),
            &[],
            &[],
            Some("github:o/r@latest/x.wasm"),
        )
        .unwrap();
        assert!(
            text.contains("source = \"github:o/r@latest/x.wasm\""),
            "{text}"
        );
        let raw: crate::config::RawConfig = toml::from_str(&text).unwrap();
        assert_eq!(
            raw.plugins[0].source.as_deref(),
            Some("github:o/r@latest/x.wasm")
        );

        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("tools")).unwrap();
        std::fs::write(d.path().join("tools/y.wasm"), b"\0asm\x01\0\0\0").unwrap();
        std::fs::write(
            d.path().join("rosfix.toml"),
            "[[plugins]]\npath = \"tools/y.wasm\"\n",
        )
        .unwrap();
        let got = update(d.path(), &[], false, false).unwrap();
        assert_eq!(got, [("y".to_string(), Update::NoSource)]);
        assert!(update(d.path(), &["nope".into()], false, false).is_err());
    }

    #[test]
    fn release_urls_name_their_repository() {
        assert_eq!(
            github_repo("https://github.com/o/r/releases/latest/download/x.wasm").as_deref(),
            Some("o/r")
        );
        assert_eq!(
            github_repo("https://github.com/o/r/releases/download/v1/x.wasm").as_deref(),
            Some("o/r")
        );
        assert_eq!(github_repo("https://example.com/o/r/releases/x.wasm"), None);
        assert_eq!(github_repo("https://github.com/o/r/raw/main/x.wasm"), None);
    }
}
