//! `rosfix model list` / `rosfix model pull` on the binary.

use std::process::Command;

fn rosfix(cache: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_rosfix"))
        .args(args)
        .env("ROSFIX_CACHE_DIR", cache)
        .output()
        .expect("run rosfix");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn list_and_pull_without_a_released_tier() {
    let cache = std::env::temp_dir().join(format!("rosfix-model-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache);

    let (code, out, _) = rosfix(&cache, &["model", "list"]);
    assert_eq!(code, 0);
    for s in [
        "builtin",
        "nano",
        "mini",
        "base",
        "not released",
        "Model directory:",
    ] {
        assert!(out.contains(s), "{s} missing from:\n{out}");
    }
    assert!(
        out.contains(&cache.join("models").display().to_string()),
        "{out}"
    );

    // Nothing is released: pulling explains it, downloads nothing and fails.
    let (code, out, err) = rosfix(&cache, &["model", "pull", "nano"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("has not been released"), "{err}");
    assert!(!cache.join("models").join("nano.rfm").exists());

    let (code, _, err) = rosfix(&cache, &["model", "pull", "gigantic"]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown model"), "{err}");

    // --model nano falls back to the built-in ranker and points at the right fix.
    let ws = cache.join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    let (_, _, err) = rosfix(
        &cache,
        &["check", ws.to_str().unwrap(), "--assist", "--model", "nano"],
    );
    assert!(
        err.contains("no nano model installed") && err.contains("using the built-in ranker"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&cache);
}
