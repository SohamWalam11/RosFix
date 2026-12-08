//! The plugin result cache, across processes: a second `rosfix` run reuses the output the
//! first one stored, unless the entry sets `cache = false`. Its own test binary, because
//! it points ROSFIX_CACHE_DIR at a temporary directory.

#![cfg(feature = "plugins")]

use std::path::Path;
use std::process::Command;

const MANIFEST: &str = "<?xml version=\"1.0\"?>\n<package format=\"3\"><name>pkg</name>\
                        <export><build_type>ament_python</build_type></export></package>\n";
const LAUNCH: &str = "from launch import LaunchDescription\nip = '10.0.0.1'\n\
                      def generate_launch_description():\n    return LaunchDescription([])\n";
const OUT: &str = r#"{"findings":[{"path":"pkg/launch/a.launch.py","line":2,"rule":"r","message":"from the plugin"}]}"#;

/// A WAT plugin that prints `OUT`.
fn printer() -> String {
    let escaped: String = OUT.bytes().map(|b| format!("\\{b:02x}")).collect();
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $w (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 1024) "{escaped}")
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 1024))
    (i32.store (i32.const 4) (i32.const {len}))
    (drop (call $w (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))))"#,
        len = OUT.len()
    )
}

fn workspace(dir: &Path, toml: &str) {
    for (rel, text) in [
        ("pkg/package.xml", MANIFEST),
        ("pkg/launch/a.launch.py", LAUNCH),
        ("rosfix.toml", toml),
        ("tools/demo.wat", &printer()),
    ] {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
}

fn rosfix(dir: &Path, cache: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_rosfix"))
        .arg(dir)
        .arg("--no-ros")
        .env("ROSFIX_CACHE_DIR", cache)
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn entries(cache: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(cache.join("plugin-results"))
        .map(|d| d.filter_map(Result::ok).map(|e| e.path()).collect())
        .unwrap_or_default()
}

#[test]
fn a_second_run_reuses_the_stored_output_unless_caching_is_off() {
    let cache = tempfile::tempdir().unwrap();
    let ws = tempfile::tempdir().unwrap();
    workspace(ws.path(), "[[plugins]]\npath = \"tools/demo.wat\"\n");

    let first = rosfix(ws.path(), cache.path());
    assert!(first.contains("from the plugin"), "{first}");
    let stored = entries(cache.path());
    assert_eq!(stored.len(), 1, "{stored:?}");
    let text = std::fs::read_to_string(&stored[0]).unwrap();
    assert!(text.contains("from the plugin"), "{text}");

    // Rewrite the stored output: the next run must report it without running the plugin.
    std::fs::write(
        &stored[0],
        text.replace("from the plugin", "from the cache"),
    )
    .unwrap();
    assert!(rosfix(ws.path(), cache.path()).contains("from the cache"));

    // A changed input is a new key: the plugin runs again.
    std::fs::write(
        ws.path().join("pkg/launch/a.launch.py"),
        format!("{LAUNCH}# edited\n"),
    )
    .unwrap();
    assert!(rosfix(ws.path(), cache.path()).contains("from the plugin"));
    assert_eq!(entries(cache.path()).len(), 2);

    // `cache = false`: always run, store nothing.
    let off = tempfile::tempdir().unwrap();
    let ws2 = tempfile::tempdir().unwrap();
    workspace(
        ws2.path(),
        "[[plugins]]\npath = \"tools/demo.wat\"\ncache = false\n",
    );
    assert!(rosfix(ws2.path(), off.path()).contains("from the plugin"));
    assert!(entries(off.path()).is_empty());
}
