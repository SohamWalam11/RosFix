//! The Python runtime for `.py` plugins: a WASI component (CPython plus the
//! `rosfix-plugin` SDK, built from `sdk/python/runtime`) that runs a rule file sent in its
//! input. Each rosfix release pins one runtime by SHA-256 (`ROSFIX_PY_RUNTIME_SHA256` at
//! build time). `rosfix plugin install-runtime` downloads it from the release into the
//! cache; analysis never downloads anything.

use std::path::{Path, PathBuf};

/// Asset name of the runtime in a GitHub release.
pub const ASSET: &str = "rosfix-python-runtime.wasm";
/// The runtime embeds CPython: about 19 MB.
#[cfg(feature = "plugins")]
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// SHA-256 of the runtime released with this rosfix, if this build pins one.
pub fn pinned_sha256() -> Option<&'static str> {
    option_env!("ROSFIX_PY_RUNTIME_SHA256").filter(|s| s.len() == 64)
}

/// Where this rosfix's release publishes the runtime.
pub fn release_url() -> String {
    format!(
        "https://github.com/SohamWalam11/RosFix/releases/download/v{}/{ASSET}",
        env!("CARGO_PKG_VERSION")
    )
}

fn dir() -> Option<PathBuf> {
    crate::pack::cache_root().map(|r| r.join("python-runtime"))
}

/// The installed, pinned runtime, or why there is none (with the command that fixes it).
pub fn installed() -> Result<PathBuf, String> {
    let sha = pinned_sha256().ok_or(
        "this rosfix build has no Python runtime pinned; set `runtime = \"path/to/rosfix-python-runtime.wasm\"` \
         on the plugin (build it from sdk/python/runtime)",
    )?;
    let path = dir()
        .ok_or("no cache directory for the Python runtime (set ROSFIX_CACHE_DIR)")?
        .join(format!("{sha}.wasm"));
    if path.is_file() {
        Ok(path)
    } else {
        Err("the Python runtime is not installed; run `rosfix plugin install-runtime` once".into())
    }
}

/// Downloads the pinned runtime into the cache and checks its hash.
#[cfg(feature = "plugins")]
pub fn install() -> Result<String, String> {
    if let Ok(p) = installed() {
        return Ok(format!(
            "the Python runtime is already installed ({}){}",
            p.display(),
            precompile(&p)
        ));
    }
    let sha = pinned_sha256().ok_or("this rosfix build has no Python runtime pinned")?;
    let dir = dir().ok_or("no cache directory (set ROSFIX_CACHE_DIR)")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!(".{sha}.part"));
    let url = release_url();
    crate::plugin_manage::download(&url, &part, MAX_BYTES)?;
    let path = dir.join(format!("{sha}.wasm"));
    verify_and_move(&part, &path, sha)?;
    Ok(format!(
        "installed the Python runtime to {}{}",
        path.display(),
        precompile(&path)
    ))
}

/// Compiles the runtime now, so the first `.py` plugin run does not; a note for the
/// install message. A failure here is reported, not fatal: the run would compile again.
#[cfg(feature = "plugins")]
fn precompile(path: &Path) -> String {
    eprintln!("rosfix: compiling the Python runtime (once; later runs load the compiled code)");
    match crate::agents::plugins::precompile(path) {
        Ok(t) => format!(
            "
compiled it in {:.1} s",
            t.as_secs_f64()
        ),
        Err(e) => format!(
            "
warning: compiling it failed ({e}); the first .py run will retry"
        ),
    }
}

/// Checks `part` against `sha` and renames it to `dest`; removes it on a mismatch.
#[cfg(feature = "plugins")]
fn verify_and_move(part: &Path, dest: &Path, sha: &str) -> Result<(), String> {
    let bytes = std::fs::read(part).map_err(|e| format!("{}: {e}", part.display()))?;
    let actual = crate::plugin_kit::sha256_hex(&bytes);
    if actual != sha {
        let _ = std::fs::remove_file(part);
        return Err(format!(
            "the downloaded runtime has sha256 {actual}, expected {sha}; nothing was installed"
        ));
    }
    std::fs::rename(part, dest).map_err(|e| format!("{}: {e}", dest.display()))
}

/// The runtime for a `.py` plugin: its own `runtime` (relative to `root`), else the
/// installed release runtime.
pub fn for_plugin(root: &Path, runtime: Option<&str>) -> Result<PathBuf, String> {
    match runtime {
        Some(r) => Ok(root.join(r)),
        None => installed(),
    }
}

#[cfg(all(test, feature = "plugins"))]
mod tests {
    use super::*;

    #[test]
    fn a_download_with_the_wrong_hash_is_not_installed() {
        let d = tempfile::tempdir().unwrap();
        let part = d.path().join(".x.part");
        std::fs::write(&part, b"runtime").unwrap();
        let dest = d.path().join("x.wasm");
        let err = verify_and_move(&part, &dest, &"0".repeat(64)).unwrap_err();
        assert!(err.contains("nothing was installed"), "{err}");
        assert!(!part.exists() && !dest.exists());

        std::fs::write(&part, b"runtime").unwrap();
        let sha = crate::plugin_kit::sha256_hex(b"runtime");
        verify_and_move(&part, &dest, &sha).unwrap();
        assert!(dest.is_file());
    }

    #[test]
    fn a_plugin_runtime_is_relative_to_the_workspace() {
        let p = for_plugin(Path::new("/ws"), Some("tools/rt.wasm")).unwrap();
        assert!(p.ends_with("tools/rt.wasm"));
        assert!(release_url().ends_with("/rosfix-python-runtime.wasm"));
    }
}
