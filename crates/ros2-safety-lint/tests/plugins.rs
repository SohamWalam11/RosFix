//! WebAssembly rule plugins end to end: rosfix.toml → sandbox → W001/W002 diagnostics.
//! The plugins are small WAT modules (hostbound compiles text as well as binary).

#![cfg(feature = "plugins")]

use rosfix::config::Config;
use rosfix::diag::Diagnostic;
use rosfix::engine::{Analysis, Options, analyze};
use rosfix::rules::Severity;
use std::path::Path;
use std::sync::Arc;

const LAUNCH: &str = "from launch import LaunchDescription\n\
                      ip = '192.168.1.20'\n\
                      def generate_launch_description():\n    return LaunchDescription([])\n";
const MANIFEST: &str = "<?xml version=\"1.0\"?>\n<package format=\"3\">\n  <name>pkg</name>\n  \
                        <version>0.0.1</version>\n  <description>d</description>\n  \
                        <maintainer email=\"a@b.c\">a</maintainer>\n  <license>MIT</license>\n  \
                        <buildtool_depend>ament_python</buildtool_depend>\n  \
                        <export><build_type>ament_python</build_type></export>\n</package>\n";

fn workspace(launch: &str, toml: &str, plugin: &str) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let w = |rel: &str, text: &str| {
        let p = t.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    w("pkg/package.xml", MANIFEST);
    w("pkg/launch/robot.launch.py", launch);
    w("rosfix.toml", toml);
    w("tools/demo.wat", plugin);
    t
}

fn run(dir: &Path) -> Analysis {
    let config = Config::load_from_dir(dir).unwrap();
    analyze(dir, &config, &Options::default())
}

fn by_rule<'a>(a: &'a Analysis, rule: &str) -> Vec<&'a Diagnostic> {
    a.diagnostics.iter().filter(|d| d.rule == rule).collect()
}

const TOML: &str = "[[plugins]]\npath = \"tools/demo.wat\"\n";

/// A plugin that writes `out` to stdout and exits 0.
fn printer(out: &str) -> String {
    let escaped: String = out.bytes().map(|b| format!("\\{b:02x}")).collect();
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $w (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 1024) "{escaped}")
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 1024))
    (i32.store (i32.const 4) (i32.const {len}))
    (drop (call $w (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))))"#,
        len = out.len()
    )
}

const FINDING: &str = r#"{"findings":[{"path":"pkg/launch/robot.launch.py","line":2,"column":6,
"rule":"no-ip","message":"hardcoded address","severity":"error","help":"use a parameter"}]}"#;

#[test]
fn a_plugin_finding_becomes_w001() {
    let t = workspace(LAUNCH, TOML, &printer(FINDING));
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    let w = by_rule(&a, "W001");
    assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
    let d = w[0];
    assert_eq!(d.message, "demo/no-ip: hardcoded address");
    assert_eq!(d.severity, Severity::Error);
    assert_eq!(d.help.as_deref(), Some("use a parameter"));
    let file = a.index.file(d.loc.file);
    assert_eq!(file.rel_path, "pkg/launch/robot.launch.py");
    assert_eq!(file.line_col(d.loc.start), (2, 6));
    assert_eq!(file.slice(d.loc), "'192.168.1.20'");
}

#[test]
fn sarif_names_the_plugin_and_its_rule() {
    let t = workspace(LAUNCH, TOML, &printer(FINDING));
    let a = run(t.path());
    let sarif: serde_json::Value = serde_json::from_str(&rosfix::report::sarif(&a)).unwrap();
    let result = sarif["runs"][0]["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["ruleId"] == "demo/no-ip")
        .expect("the plugin rule in SARIF");
    let index = result["ruleIndex"].as_u64().unwrap() as usize;
    let rule = &sarif["runs"][0]["tool"]["driver"]["rules"][index];
    assert_eq!(rule["id"], "demo/no-ip");
    assert_eq!(rule["properties"]["rosfixRule"], "W001");
    assert!(rule["helpUri"].as_str().unwrap().ends_with("RULES.md#w001"));
    // Provenance: the exact module and sandbox limits that produced the findings.
    let sandbox = &rule["properties"]["sandbox"];
    let module = std::fs::read(t.path().join("tools/demo.wat")).unwrap();
    assert_eq!(
        sandbox["module_sha256"],
        rosfix::plugin_kit::sha256_hex(&module)
    );
    assert_eq!(sandbox["path"], "tools/demo.wat");
    assert_eq!(sandbox["pinned"], false);
    assert_eq!(sandbox["fuel"], 2_000_000_000u64);
    assert_eq!(sandbox["memory_bytes"], 256u64 << 20);
    assert_eq!(result["properties"]["rosfixRule"], "W001");
    assert_eq!(result["properties"]["plugin"], "demo");
    assert_eq!(result["properties"]["pluginRule"], "no-ip");
    assert_eq!(result["level"], "error");
}

#[test]
fn suppression_comments_apply_to_plugin_findings() {
    let launch = LAUNCH.replace(
        "ip = '192.168.1.20'",
        "ip = '192.168.1.20'  # rosfix: ignore[W001]",
    );
    let t = workspace(&launch, TOML, &printer(FINDING));
    let a = run(t.path());
    assert!(by_rule(&a, "W001").is_empty());
    assert_eq!(a.suppressed, 1);
}

fn failure(a: &Analysis) -> &Diagnostic {
    let w = by_rule(a, "W002");
    assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
    let d = w[0];
    let file = a.index.file(d.loc.file);
    assert_eq!(file.rel_path, "rosfix.toml");
    assert_eq!(
        file.slice(d.loc),
        "tools/demo.wat",
        "W002 points at the entry"
    );
    d
}

#[test]
fn a_runaway_plugin_is_stopped_and_reported() {
    let toml = format!("{TOML}fuel = 1000000\n");
    let t = workspace(
        LAUNCH,
        &toml,
        r#"(module (func (export "_start") (loop (br 0))))"#,
    );
    let a = run(t.path());
    let d = failure(&a);
    assert!(d.message.contains("fuel exhausted"), "{}", d.message);
    // The help says which line to add.
    let help = d.help.as_deref().unwrap_or_default();
    assert!(help.contains("fuel = 4000000"), "{help}");
    assert!(by_rule(&a, "W001").is_empty());
}

#[test]
fn a_plugin_that_never_returns_hits_the_timeout() {
    let toml = format!("{TOML}fuel = 1000000000000\ntimeout_ms = 200\n");
    let t = workspace(
        LAUNCH,
        &toml,
        r#"(module (func (export "_start") (loop (br 0))))"#,
    );
    let start = std::time::Instant::now();
    let a = run(t.path());
    assert!(failure(&a).message.contains("timed out"));
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn output_that_is_not_plugin_json_is_reported() {
    let t = workspace(LAUNCH, TOML, &printer("hello"));
    let a = run(t.path());
    assert!(failure(&a).message.contains("not rosfix plugin JSON"));
}

#[test]
fn invalid_findings_are_dropped_and_reported() {
    let out = r#"{"findings":[
      {"path":"elsewhere/x.py","line":1,"rule":"r","message":"m"},
      {"path":"pkg/launch/robot.launch.py","line":1,"rule":"r","message":"m","severity":"fatal"},
      {"path":"pkg/launch/robot.launch.py","line":99,"rule":"r","message":"m"},
      {"path":"pkg/launch/robot.launch.py","line":1,"rule":"r","message":"kept"}]}"#;
    let t = workspace(LAUNCH, TOML, &printer(out));
    let a = run(t.path());
    let d = failure(&a);
    assert!(
        d.message.contains("3 finding(s) were invalid"),
        "{}",
        d.message
    );
    assert!(d.message.contains("elsewhere/x.py"), "{}", d.message);
    assert_eq!(by_rule(&a, "W001").len(), 1);
}

#[test]
fn kinds_limits_the_files_a_plugin_gets_and_may_report_on() {
    // A parameter file no launch file loads: neither given (kinds) nor in the graph.
    let out =
        r#"{"findings":[{"path":"pkg/config/extra.yaml","line":1,"rule":"r","message":"m"}]}"#;
    let toml = format!("{TOML}kinds = [\"manifest\"]\n");
    let t = workspace(LAUNCH, &toml, &printer(out));
    std::fs::create_dir_all(t.path().join("pkg/config")).unwrap();
    std::fs::write(
        t.path().join("pkg/config/extra.yaml"),
        "n:\n  ros__parameters:\n    a: 1\n",
    )
    .unwrap();
    let a = run(t.path());
    assert!(
        failure(&a)
            .message
            .contains("not one of the files it was given")
    );
    assert!(by_rule(&a, "W001").is_empty());
}

#[test]
fn graph_locations_are_reportable_even_when_kinds_leaves_the_file_out() {
    // The launch file is not sent as text (kinds = manifest) but is in the graph.
    let toml = format!("{TOML}kinds = [\"manifest\"]\n");
    let t = workspace(LAUNCH, &toml, &printer(FINDING));
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    assert_eq!(by_rule(&a, "W001").len(), 1);
}

#[test]
fn ungranted_imports_are_refused_before_running() {
    let t = workspace(
        LAUNCH,
        TOML,
        r#"(module (import "env" "system" (func (param i32))) (func (export "_start")))"#,
    );
    let a = run(t.path());
    let d = failure(&a);
    assert!(d.message.contains("could not be loaded"), "{}", d.message);
    assert!(d.message.contains("env::system"), "{}", d.message);
}

#[test]
fn a_missing_plugin_file_is_reported() {
    let t = workspace(LAUNCH, "[[plugins]]\npath = \"tools/demo.wat\"\n", "");
    std::fs::remove_file(t.path().join("tools/demo.wat")).unwrap();
    let a = run(t.path());
    assert!(failure(&a).message.contains("cannot read"));
}

/// Copies stdin to stderr and exits 1, so the input shows up in the W002 help text.
const ECHO_INPUT: &str = r#"(module
  (import "wasi_snapshot_preview1" "fd_read" (func $r (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $w (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
  (memory (export "memory") 2)
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 1024))
    (i32.store (i32.const 4) (i32.const 65536))
    (drop (call $r (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8)))
    (i32.store (i32.const 4) (i32.load (i32.const 8)))
    (drop (call $w (i32.const 2) (i32.const 0) (i32.const 1) (i32.const 8)))
    (call $exit (i32.const 1))))"#;

#[test]
fn plugins_receive_the_protocol_input() {
    let toml = format!("{TOML}kinds = [\"launch_py\"]\n");
    let t = workspace(LAUNCH, &toml, ECHO_INPUT);
    let a = run(t.path());
    let d = failure(&a);
    assert!(d.message.contains("exited with code 1"), "{}", d.message);
    let input = d.help.as_deref().unwrap_or_default();
    for want in [
        r#""protocol":1"#,
        r#""plugin":"demo""#,
        r#""path":"pkg/launch/robot.launch.py""#,
        r#""kind":"launch_py""#,
    ] {
        assert!(input.contains(want), "missing {want} in {input}");
    }
    assert!(
        !input.contains("package.xml"),
        "kinds filter ignored: {input}"
    );
    assert!(
        !input.contains("rosfix.toml"),
        "config sent to plugin: {input}"
    );
}

#[test]
fn a_sha256_pin_blocks_a_changed_plugin() {
    let plugin = printer(FINDING);
    let wrong = "0".repeat(64);
    let toml = format!("{TOML}sha256 = \"{wrong}\"\n");
    let t = workspace(LAUNCH, &toml, &plugin);
    let a = run(t.path());
    let d = failure(&a);
    assert!(
        d.message.contains("does not match its pinned sha256"),
        "{}",
        d.message
    );
    assert!(
        by_rule(&a, "W001").is_empty(),
        "a mismatched plugin must not run"
    );

    // The help text names the actual hash; pinning it lets the plugin run.
    let help = d.help.clone().unwrap_or_default();
    let actual = help
        .lines()
        .find_map(|l| l.strip_prefix("actual   "))
        .unwrap()
        .to_string();
    std::fs::write(
        t.path().join("rosfix.toml"),
        format!("{TOML}sha256 = \"{actual}\"\n"),
    )
    .unwrap();
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    assert_eq!(by_rule(&a, "W001").len(), 1);
}

#[test]
fn plugins_receive_the_launch_graph() {
    let launch = "from launch import LaunchDescription\n\
                  from launch_ros.actions import Node\n\
                  def generate_launch_description():\n    return LaunchDescription([\n        \
                  Node(package='pkg', executable='driver', name='drv', namespace='robot',\n             \
                  parameters=[{'rate': 5}], remappings=[('scan', '/front/scan')]),\n    ])\n";
    let toml = format!("{TOML}kinds = [\"manifest\"]\n");
    let t = workspace(launch, &toml, ECHO_INPUT);
    let a = run(t.path());
    let input = failure(&a).help.clone().unwrap_or_default();
    for want in [
        r#""graph":{"launch_files":[{"root":"pkg/launch/robot.launch.py""#,
        r#""kind":"node""#,
        r#""package":"pkg""#,
        r#""executable":"driver""#,
        r#""fq_name":"/robot/drv""#,
        r#""name":"rate","value":5"#,
        // Remaps arrive fully resolved against the node's namespace.
        r#""from":"/robot/scan","to":"/front/scan""#,
        r#""declared_at":{"path":"pkg/launch/robot.launch.py","line":5"#,
    ] {
        assert!(input.contains(want), "missing {want} in {input}");
    }
}

/// A launch file whose `launch_ros` import has no dependency in MANIFEST: rosfix's L002
/// safe fix adds `<exec_depend>launch_ros</exec_depend>` to pkg/package.xml.
const FIXABLE_LAUNCH: &str = "from launch import LaunchDescription\n\
                              from launch_ros.actions import Node\n\n\
                              def generate_launch_description():\n    return LaunchDescription([])\n";

/// A plugin that reports a warning on pkg/package.xml only when its input contains
/// `needle`, and no findings otherwise.
fn flags_when_input_contains(needle: &str) -> String {
    reports_when_input_contains(
        needle,
        r#"{"findings":[{"path":"pkg/package.xml","line":1,"rule":"dep","message":"patched manifest rejected","severity":"warning"}]}"#,
    )
}

/// A plugin that prints `found` when its input contains `needle`, and no findings
/// otherwise.
fn reports_when_input_contains(needle: &str, found: &str) -> String {
    assert!(found.len() < 1024, "`found` must fit its data segment");
    let hex = |s: &str| -> String { s.bytes().map(|b| format!("\\{b:02x}")).collect() };
    let none = r#"{"findings":[]}"#;
    format!(
        r#"(module
  (import "wasi_snapshot_preview1" "fd_read" (func $r (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "fd_write" (func $w (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 4)
  (data (i32.const 64) "{needle_hex}")
  (data (i32.const 1024) "{found_hex}")
  (data (i32.const 2048) "{none_hex}")
  (func (export "_start")
    (local $n i32) (local $i i32) (local $j i32) (local $hit i32)
    (i32.store (i32.const 0) (i32.const 4096))
    (i32.store (i32.const 4) (i32.const 200000))
    (drop (call $r (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8)))
    (local.set $n (i32.load (i32.const 8)))
    (block $done
      (loop $outer
        (br_if $done (i32.gt_s (i32.add (local.get $i) (i32.const {nlen})) (local.get $n)))
        (local.set $j (i32.const 0))
        (block $miss
          (loop $inner
            (br_if $miss (i32.ne
              (i32.load8_u (i32.add (i32.add (i32.const 4096) (local.get $i)) (local.get $j)))
              (i32.load8_u (i32.add (i32.const 64) (local.get $j)))))
            (local.set $j (i32.add (local.get $j) (i32.const 1)))
            (br_if $inner (i32.lt_u (local.get $j) (i32.const {nlen}))))
          (local.set $hit (i32.const 1))
          (br $done))
        (local.set $i (i32.add (local.get $i) (i32.const 1)))
        (br $outer)))
    (i32.store (i32.const 0) (select (i32.const 1024) (i32.const 2048) (local.get $hit)))
    (i32.store (i32.const 4) (select (i32.const {flen}) (i32.const {elen}) (local.get $hit)))
    (drop (call $w (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))))"#,
        needle_hex = hex(needle),
        found_hex = hex(found),
        none_hex = hex(none),
        nlen = needle.len(),
        flen = found.len(),
        elen = none.len(),
    )
}

fn fix_report(dir: &Path) -> rosfix::fix::FixReport {
    let config = Config::load_from_dir(dir).unwrap();
    let opts = Options::default();
    let a = analyze(dir, &config, &opts);
    rosfix::fix::run(dir, &config, &opts, &a, false)
}

fn adds_launch_ros(f: &rosfix::fix::PlannedFix) -> bool {
    f.edits.iter().any(|e| e.replacement.contains("launch_ros"))
}

#[test]
fn a_new_sandboxed_plugin_finding_rejects_the_fix() {
    let toml = format!("{TOML}kinds = [\"manifest\"]\n");
    // Control: a plugin that never objects lets the fix through.
    let t = workspace(FIXABLE_LAUNCH, &toml, &printer(r#"{"findings":[]}"#));
    let r = fix_report(t.path());
    assert!(r.applied.iter().any(adds_launch_ros), "{:#?}", r.rejected);

    // The same fix, but the sandboxed plugin flags the patched manifest (as a warning).
    let t = workspace(
        FIXABLE_LAUNCH,
        &toml,
        &flags_when_input_contains("depend>launch_ros"),
    );
    let r = fix_report(t.path());
    assert!(!r.applied.iter().any(adds_launch_ros), "{:#?}", r.applied);
    assert!(
        r.rejected.iter().any(|(f, why)| adds_launch_ros(f)
            && why.contains("sandboxed plugin reports a new finding")
            && why.contains("patched manifest rejected")),
        "{:#?}",
        r.rejected
    );
    assert!(r.files.values().all(|(_, new)| !new.contains("launch_ros")));
}

#[test]
fn a_plugin_that_does_not_finish_blocks_every_fix() {
    let toml = format!("{TOML}fuel = 1000000\n");
    let t = workspace(
        FIXABLE_LAUNCH,
        &toml,
        r#"(module (func (export "_start") (loop (br 0))))"#,
    );
    let r = fix_report(t.path());
    assert!(r.applied.is_empty(), "{:#?}", r.applied);
    assert!(r.files.is_empty());
    assert!(!r.rejected.is_empty());
    assert!(r.rejected.iter().all(
        |(_, why)| why.contains("sandboxed plugin check did not complete")
            && why.contains("fuel exhausted")
    ));
}

#[test]
fn a_rebuilt_plugin_is_rerun_on_reanalysis() {
    let t = workspace(LAUNCH, TOML, &printer(FINDING));
    let config = Config::load_from_dir(t.path()).unwrap();
    let first = analyze(t.path(), &config, &Options::default());
    assert_eq!(by_rule(&first, "W001").len(), 1);

    std::fs::write(
        t.path().join("tools/demo.wat"),
        printer(&FINDING.replace("hardcoded address", "changed")),
    )
    .unwrap();
    let opts = Options {
        previous: Some(Arc::new(first.snapshot())),
        ..Options::default()
    };
    let second = analyze(t.path(), &config, &opts);
    let w = by_rule(&second, "W001");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].message, "demo/no-ip: changed");
}

/// Builds `examples/plugins/<name>` (a plugin written with the `rosfix-plugin`
/// SDK) for `wasm32-wasip1` and returns the `.wasm` path. Every other test here uses a
/// hand-written WAT module; this one proves a compiled SDK plugin works in rosfix.
fn build_sdk_example(name: &str) -> std::path::PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../examples/plugins/{name}/Cargo.toml"));
    // A private target directory: no lock contention with the outer `cargo test`.
    let target_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("sdk-example");
    let out = std::process::Command::new(env!("CARGO"))
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-wasip1",
            "--manifest-path",
        ])
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target_dir)
        .output()
        .expect("run cargo");
    assert!(
        out.status.success(),
        "building the SDK example failed (is the target installed? `rustup target add wasm32-wasip1`):\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    target_dir.join(format!("wasm32-wasip1/release/rosfix-plugin-{name}.wasm"))
}

#[test]
fn a_plugin_built_with_the_sdk_runs_end_to_end() {
    let wasm = build_sdk_example("no-hardcoded-ip");
    let t = workspace(LAUNCH, "[[plugins]]\npath = \"tools/ip.wasm\"\n", "");
    std::fs::copy(&wasm, t.path().join("tools/ip.wasm")).unwrap();
    std::fs::create_dir_all(t.path().join("pkg/config")).unwrap();
    std::fs::write(
        t.path().join("pkg/config/params.yaml"),
        "node:\n  ros__parameters:\n    host: 10.0.0.7\n    local: 127.0.0.1\n",
    )
    .unwrap();

    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    let mut got: Vec<(String, (usize, usize), String)> = by_rule(&a, "W001")
        .into_iter()
        .map(|d| {
            let f = a.index.file(d.loc.file);
            (
                f.rel_path.clone(),
                f.line_col(d.loc.start),
                d.message.clone(),
            )
        })
        .collect();
    got.sort();
    assert_eq!(got.len(), 2, "{got:#?}");
    assert_eq!(got[0].0, "pkg/config/params.yaml");
    assert_eq!(got[0].1, (3, 11));
    assert!(
        got[0]
            .2
            .ends_with("hardcoded-ipv4: IPv4 address `10.0.0.7` is hard-coded"),
        "{got:#?}"
    );
    assert_eq!(got[1].0, "pkg/launch/robot.launch.py");
    assert_eq!(got[1].1, (2, 7));
    assert!(got[1].2.contains("`192.168.1.20`"), "{got:#?}");
    // Loopback is allowed by the rule, so 127.0.0.1 must not be reported.
    assert!(got.iter().all(|g| !g.2.contains("127.0.0.1")));
}

/// W001 findings as `path:line message`, sorted, for compact assertions.
fn w001(a: &Analysis) -> Vec<String> {
    let mut v: Vec<String> = by_rule(a, "W001")
        .into_iter()
        .map(|d| {
            let f = a.index.file(d.loc.file);
            format!("{}:{} {}", f.rel_path, f.line_col(d.loc.start).0, d.message)
        })
        .collect();
    v.sort();
    v
}

#[test]
fn the_sdk_use_sim_time_example_reads_launch_graph_parameters() {
    let launch = "from launch import LaunchDescription\n\
                  from launch_ros.actions import Node\n\
                  def generate_launch_description():\n    return LaunchDescription([\n        \
                  Node(package='pkg', executable='a', name='a', parameters=[{'use_sim_time': True}]),\n        \
                  Node(package='pkg', executable='b', name='b', namespace='robot'),\n    ])\n";
    let wasm = build_sdk_example("require-use-sim-time");
    let t = workspace(launch, "[[plugins]]\npath = \"tools/sim.wasm\"\n", "");
    std::fs::copy(&wasm, t.path().join("tools/sim.wasm")).unwrap();
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    assert_eq!(
        w001(&a),
        [
            "pkg/launch/robot.launch.py:6 sim/use-sim-time-unset: `/robot/b` does not set use_sim_time"
        ]
    );
}

#[test]
fn the_sdk_topic_naming_example_reads_endpoints_from_source() {
    let launch = "from launch import LaunchDescription\n\
                  from launch_ros.actions import Node\n\
                  def generate_launch_description():\n    return LaunchDescription([\n        \
                  Node(package='cam', executable='driver', name='driver', namespace='front'),\n    ])\n";
    let wasm = build_sdk_example("topic-naming");
    let t = workspace(launch, "[[plugins]]\npath = \"tools/names.wasm\"\n", "");
    std::fs::copy(&wasm, t.path().join("tools/names.wasm")).unwrap();
    let w = |rel: &str, text: &str| {
        let p = t.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    w(
        "cam/package.xml",
        "<?xml version=\"1.0\"?>\n<package format=\"3\">\n  <name>cam</name>\n  <version>0.0.1</version>\n  \
         <description>d</description>\n  <maintainer email=\"a@b.c\">a</maintainer>\n  <license>MIT</license>\n  \
         <buildtool_depend>ament_cmake</buildtool_depend>\n  <depend>rclcpp</depend>\n  <depend>sensor_msgs</depend>\n  \
         <export><build_type>ament_cmake</build_type></export>\n</package>\n",
    );
    w(
        "cam/CMakeLists.txt",
        "cmake_minimum_required(VERSION 3.8)\nproject(cam)\nfind_package(ament_cmake REQUIRED)\n\
         find_package(rclcpp REQUIRED)\nfind_package(sensor_msgs REQUIRED)\nadd_executable(driver src/driver.cpp)\n\
         ament_target_dependencies(driver rclcpp sensor_msgs)\ninstall(TARGETS driver DESTINATION lib/${PROJECT_NAME})\n\
         ament_package()\n",
    );
    w(
        "cam/src/driver.cpp",
        "#include <rclcpp/rclcpp.hpp>\n#include <sensor_msgs/msg/image.hpp>\n\
         class Driver : public rclcpp::Node {\n public:\n  Driver() : Node(\"driver\") {\n    \
         bad_ = create_publisher<sensor_msgs::msg::Image>(\"imageRaw\", 10);\n    \
         ok_ = create_publisher<sensor_msgs::msg::Image>(\"image_raw\", 10);\n  }\n};\n",
    );
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    assert_eq!(
        w001(&a),
        [
            "cam/src/driver.cpp:6 names/topic-not-snake-case: topic `/front/imageRaw` is not lowercase snake_case"
        ]
    );
    // The SDK's rename fix arrives as a suggestion; with `allow_fixes` it is verified
    // and applied.
    let fix = by_rule(&a, "W001")[0].fix.as_ref().expect("fix attached");
    assert_eq!(fix.safety, rosfix::diag::FixSafety::Suggestion);
    let w001_fixes =
        |r: &rosfix::fix::FixReport| r.applied.iter().filter(|f| f.rule == "W001").count();
    assert_eq!(w001_fixes(&fix_report(t.path())), 0);
    std::fs::write(
        t.path().join("rosfix.toml"),
        "[[plugins]]\npath = \"tools/names.wasm\"\nallow_fixes = true\n",
    )
    .unwrap();
    let r = fix_report(t.path());
    assert_eq!(w001_fixes(&r), 1, "{:#?}", r.rejected);
    assert!(r.files.values().any(|(_, new)| {
        new.contains("create_publisher<sensor_msgs::msg::Image>(\"image_raw\", 10);\n    ok_")
    }));
}

#[test]
fn plugin_test_runs_a_fixture_with_the_fixture_config() {
    let wasm = build_sdk_example("no-hardcoded-ip");
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("pkg/config")).unwrap();
    std::fs::write(
        t.path().join("pkg/config/a.yaml"),
        "n:\n  ros__parameters:\n    host: 10.0.0.7\n    peer: 10.1.0.9\n",
    )
    .unwrap();
    let lines: Vec<String> = rosfix::plugin_kit::run_fixture(&wasm, t.path(), None)
        .unwrap()
        .iter()
        .map(|r| r.line())
        .collect();
    assert_eq!(
        lines,
        [
            "pkg/config/a.yaml:3:11 W001 rosfix-plugin-no-hardcoded-ip/hardcoded-ipv4: IPv4 address `10.0.0.7` is hard-coded",
            "pkg/config/a.yaml:4:11 W001 rosfix-plugin-no-hardcoded-ip/hardcoded-ipv4: IPv4 address `10.1.0.9` is hard-coded",
            // Log lines are located at the plugin's entry (rosfix.toml, here implied).
            "rosfix.toml:1:1 W003 plugin `rosfix-plugin-no-hardcoded-ip`: pkg/config/a.yaml: 2 address(es)",
        ]
    );
    // The fixture's own rosfix.toml supplies the plugin's options.
    std::fs::write(
        t.path().join("rosfix.toml"),
        "[[plugins]]\npath = \"set-by-plugin-test\"\nname = \"ip\"\noptions = { allow = [\"10.0.\"] }\n",
    )
    .unwrap();
    let lines: Vec<String> = rosfix::plugin_kit::run_fixture(&wasm, t.path(), None)
        .unwrap()
        .iter()
        .map(|r| r.line())
        .collect();
    let w001: Vec<_> = lines.iter().filter(|l| l.contains(" W001 ")).collect();
    assert_eq!(w001.len(), 1, "{lines:#?}");
    assert!(w001[0].contains("ip/hardcoded-ipv4") && w001[0].contains("10.1.0.9"));
}

#[test]
fn the_sdk_ip_example_reads_options_declares_its_rule_and_logs() {
    let toml = "[[plugins]]\npath = \"tools/ip.wasm\"\noptions = { allow = [\"192.168.\"] }\n\n\
                [rules]\nW003 = \"on\"\n";
    let wasm = build_sdk_example("no-hardcoded-ip");
    let t = workspace(LAUNCH, toml, "");
    std::fs::copy(&wasm, t.path().join("tools/ip.wasm")).unwrap();
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    // 192.168.1.20 in the launch file is allowed by the option.
    assert!(by_rule(&a, "W001").is_empty(), "{:#?}", a.diagnostics);
    let logs: Vec<_> = by_rule(&a, "W003")
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(
        logs.contains(&"plugin `ip`: pkg/launch/robot.launch.py: 0 address(es)".to_owned()),
        "{logs:#?}"
    );

    // A misspelt option makes the plugin panic; the SDK's panic hook puts the cause on
    // stderr, which W002 shows.
    std::fs::write(
        t.path().join("rosfix.toml"),
        "[[plugins]]\npath = \"tools/ip.wasm\"\noptions = { alow = [\"10.\"] }\n",
    )
    .unwrap();
    let a = run(t.path());
    let w = by_rule(&a, "W002");
    assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
    let help = w[0].help.as_deref().unwrap_or("");
    assert!(help.contains("plugin panicked at"), "{help}");
    assert!(help.contains("unknown field `alow`"), "{help}");
}

#[test]
fn options_version_params_and_manifests_reach_the_plugin() {
    let toml = format!(
        "{TOML}kinds = [\"manifest\"]\ninclude = [\"params\", \"manifests\"]\n\
         options = {{ allowed = [\"10.0.0.0/8\"], strict = true }}\n"
    );
    let t = workspace(LAUNCH, &toml, ECHO_INPUT);
    std::fs::create_dir_all(t.path().join("pkg/config")).unwrap();
    std::fs::write(
        t.path().join("pkg/config/p.yaml"),
        "drv:\n  ros__parameters:\n    rate: 5\n",
    )
    .unwrap();
    let a = run(t.path());
    let input = failure(&a).help.clone().unwrap_or_default();
    for want in [
        r#""rosfix":""#,
        r#""options":{"allowed":["10.0.0.0/8"],"strict":true}"#,
        r#""params":[{"path":"pkg/config/p.yaml","sections":[{"node":"drv""#,
        r#""name":"rate","value":5"#,
        r#""manifests":[{"path":"pkg/package.xml","name":"pkg""#,
        r#""build_type":"ament_python""#,
        r#""kind":"buildtool""#,
    ] {
        assert!(input.contains(want), "missing {want} in {input}");
    }

    // Without `include` and `options`: an empty options object and no extra data.
    let t = workspace(
        LAUNCH,
        &format!("{TOML}kinds = [\"manifest\"]\n"),
        ECHO_INPUT,
    );
    let a = run(t.path());
    let input = failure(&a).help.clone().unwrap_or_default();
    assert!(input.contains(r#""options":{}"#), "{input}");
    assert!(
        !input.contains(r#""params""#) && !input.contains(r#""manifests""#),
        "{input}"
    );
}

#[test]
fn declared_rules_set_defaults_and_links_and_reject_other_ids() {
    let out = r#"{"rules":[{"id":"no-ip","summary":"Hard-coded address","severity":"error","url":"https://example.com/no-ip"}],
"findings":[{"path":"pkg/launch/robot.launch.py","line":2,"column":6,"rule":"no-ip","message":"hardcoded"},
{"path":"pkg/launch/robot.launch.py","line":2,"rule":"other","message":"x"}]}"#;
    let t = workspace(LAUNCH, TOML, &printer(out));
    let a = run(t.path());
    let w = by_rule(&a, "W001");
    assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
    assert_eq!(w[0].severity, Severity::Error, "declared default applies");
    assert_eq!(
        w[0].references,
        vec![(
            "Hard-coded address".to_string(),
            "https://example.com/no-ip".to_string()
        )]
    );
    // In SARIF the plugin rule links where the plugin said.
    let sarif: serde_json::Value = serde_json::from_str(&rosfix::report::sarif(&a)).unwrap();
    let rule = sarif["runs"][0]["tool"]["driver"]["rules"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "demo/no-ip")
        .unwrap();
    assert_eq!(rule["helpUri"], "https://example.com/no-ip");
    assert_eq!(rule["shortDescription"]["text"], "Hard-coded address");
    let f = by_rule(&a, "W002");
    assert_eq!(f.len(), 1);
    assert!(
        f[0].message.contains("not one of the rules it declared"),
        "{}",
        f[0].message
    );
}

#[test]
fn rules_in_the_plugin_entry_turn_off_or_reclassify_one_rule() {
    let off = format!("{TOML}rules = {{ no-ip = \"off\" }}\n");
    let t = workspace(LAUNCH, &off, &printer(FINDING));
    let a = run(t.path());
    assert!(by_rule(&a, "W001").is_empty() && by_rule(&a, "W002").is_empty());

    let info = format!("{TOML}rules = {{ no-ip = \"info\" }}\n");
    let t = workspace(LAUNCH, &info, &printer(FINDING));
    let a = run(t.path());
    assert_eq!(
        by_rule(&a, "W001")[0].severity,
        Severity::Info,
        "rosfix.toml wins"
    );
}

#[test]
fn related_locations_are_attached_and_validated() {
    let out = r#"{"findings":[{"path":"pkg/launch/robot.launch.py","line":2,"rule":"no-ip","message":"m",
"related":[{"path":"pkg/package.xml","line":3,"message":"package named here"}]}]}"#;
    let t = workspace(LAUNCH, TOML, &printer(out));
    let a = run(t.path());
    let d = by_rule(&a, "W001")[0];
    assert_eq!(d.related.len(), 1);
    let file = a.index.file(d.related[0].loc.file);
    assert_eq!(file.rel_path, "pkg/package.xml");
    assert_eq!(file.line_col(d.related[0].loc.start).0, 3);
    assert_eq!(d.related[0].message, "package named here");

    let bad = out.replace("pkg/package.xml", "elsewhere.txt");
    let t = workspace(LAUNCH, TOML, &printer(&bad));
    let a = run(t.path());
    assert!(by_rule(&a, "W001").is_empty());
    assert!(
        by_rule(&a, "W002")[0]
            .message
            .contains("`elsewhere.txt` is not one of the files")
    );
}

/// Replaces `'192.168.1.20'` (line 2, columns 6-19 of LAUNCH) with `'127.0.0.1'`.
const IP_FIX: &str = r#"{"findings":[{"path":"pkg/launch/robot.launch.py","line":2,"column":6,"rule":"no-ip","message":"hardcoded address","fix":{"description":"use loopback","edits":[{"path":"pkg/launch/robot.launch.py","line":2,"column":6,"end_line":2,"end_column":20,"text":"'127.0.0.1'"}]}}]}"#;

#[test]
fn plugin_fixes_are_verified_and_applied_only_when_allowed() {
    let plugin = reports_when_input_contains("192.168.1.20", IP_FIX);
    let allowed = format!("{TOML}allow_fixes = true\n");
    let t = workspace(LAUNCH, &allowed, &plugin);
    let r = fix_report(t.path());
    assert!(
        r.applied
            .iter()
            .any(|f| f.edits.iter().any(|e| e.replacement == "'127.0.0.1'")),
        "{:#?}",
        r.rejected
    );
    assert!(
        r.files
            .values()
            .any(|(_, new)| new.contains("ip = '127.0.0.1'"))
    );

    // Without `allow_fixes` the fix is only a suggestion and is never applied.
    let t = workspace(LAUNCH, TOML, &plugin);
    let a = run(t.path());
    let fix = by_rule(&a, "W001")[0].fix.as_ref().expect("fix attached");
    assert_eq!(fix.safety, rosfix::diag::FixSafety::Suggestion);
    let r = fix_report(t.path());
    assert!(r.applied.is_empty(), "{:#?}", r.applied);
}

#[test]
fn overlapping_fix_edits_are_rejected() {
    let out = IP_FIX.replace(
        r#""text":"'127.0.0.1'"}]"#,
        r#""text":"a"},{"path":"pkg/launch/robot.launch.py","line":2,"column":8,"end_line":2,"end_column":9,"text":"b"}]"#,
    );
    let t = workspace(LAUNCH, TOML, &printer(&out));
    let a = run(t.path());
    assert!(by_rule(&a, "W001").is_empty());
    assert!(by_rule(&a, "W002")[0].message.contains("overlapping edits"));
}

#[test]
fn plugin_log_lines_are_w003_and_off_by_default() {
    let out = r#"{"findings":[],"log":["matched 0 nodes"]}"#;
    let t = workspace(LAUNCH, TOML, &printer(out));
    let a = run(t.path());
    assert!(by_rule(&a, "W003").is_empty());
    assert!(by_rule(&a, "W002").is_empty());

    let on = format!("{TOML}\n[rules]\nW003 = \"on\"\n");
    let t = workspace(LAUNCH, &on, &printer(out));
    let a = run(t.path());
    let w = by_rule(&a, "W003");
    assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
    assert_eq!(w[0].message, "plugin `demo`: matched 0 nodes");
    assert_eq!(w[0].severity, Severity::Info);
}

#[test]
fn run_stats_report_fuel_time_findings_and_declared_rules() {
    let out = r#"{"rules":[{"id":"no-ip","summary":"Hard-coded address","severity":"error"}],
"findings":[{"path":"pkg/launch/robot.launch.py","line":2,"column":6,"rule":"no-ip","message":"hardcoded"}]}"#;
    let t = workspace(LAUNCH, TOML, &printer(out));
    let config = Config::load_from_dir(t.path()).unwrap();
    let a = analyze(t.path(), &config, &Options::default());
    let cx = rosfix::agents::Context {
        ix: &a.index,
        graph: &a.graph,
        config: &config,
    };
    let (diags, stats) = rosfix::agents::plugins::run_with_stats(&cx, &config.plugins[0]);
    let s = stats.expect("the plugin ran");
    assert_eq!(diags.len(), 1, "{diags:#?}");
    assert_eq!(s.findings, 1);
    assert_eq!(s.fuel_limit, 2_000_000_000);
    assert!(
        s.fuel_used > 0 && s.fuel_used < s.fuel_limit,
        "{}",
        s.fuel_used
    );
    assert_eq!(s.rules.len(), 1);
    assert_eq!(s.rules[0].id, "no-ip");
    assert_eq!(s.rules[0].severity, Some(Severity::Error));
    // What `rosfix plugin profile` shows.
    assert_eq!(s.output_bytes, out.len());
    assert!(s.input_bytes > LAUNCH.len(), "{}", s.input_bytes);
    assert_eq!((s.memory_limit, s.timeout_ms), (256 << 20, 10_000));
    assert!(s.peak_memory > 0 && s.peak_memory < s.memory_limit);
    // The input a plugin receives, as `rosfix plugin input` prints it.
    let input = rosfix::agents::plugins::input_json(&cx, &config.plugins[0]).unwrap();
    let v: serde_json::Value = serde_json::from_str(&input).unwrap();
    assert_eq!(v["protocol"], 1);
    assert_eq!(v["plugin"], "demo");
}

#[test]
fn the_cookbook_custom_rules_are_valid() {
    let doc = include_str!("../../../docs/PLUGINS.md");
    let mut blocks = 0;
    for block in doc.split("```toml").skip(1) {
        let body = block.split("```").next().unwrap();
        if body.contains("[[custom_rules]]") {
            blocks += 1;
            Config::from_raw(toml::from_str(body).unwrap(), None)
                .unwrap_or_else(|e| panic!("{e}\n{body}"));
        }
    }
    assert!(blocks >= 8, "{blocks}");
}

/// A Python rule file run by rosfix on the Python runtime. Needs a built runtime
/// (sdk/python/runtime) named by ROSFIX_TEST_PYTHON_RUNTIME; skipped without it.
#[test]
fn a_py_plugin_runs_on_the_python_runtime() {
    let Some(runtime) = std::env::var_os("ROSFIX_TEST_PYTHON_RUNTIME") else {
        eprintln!("skipped: set ROSFIX_TEST_PYTHON_RUNTIME to a built rosfix-python-runtime.wasm");
        return;
    };
    let t = workspace(LAUNCH, "", "");
    std::fs::copy(&runtime, t.path().join("tools/rt.wasm")).unwrap();
    std::fs::write(
        t.path().join("tools/no_ip.py"),
        "from rosfix_plugin import Finding, RuleInfo\n\
         RULES = [RuleInfo('no-ip', 'hard-coded address')]\n\
         def rule(input):\n    \
         return [Finding.on(at, 'no-ip', 'hardcoded') for f in input.files for at in f.find('192.168.')]\n",
    )
    .unwrap();
    std::fs::write(
        t.path().join("rosfix.toml"),
        "[[plugins]]\npath = \"tools/no_ip.py\"\nruntime = \"tools/rt.wasm\"\n",
    )
    .unwrap();
    let a = run(t.path());
    assert!(by_rule(&a, "W002").is_empty(), "{:#?}", a.diagnostics);
    let w = by_rule(&a, "W001");
    assert_eq!(w.len(), 1, "{:#?}", a.diagnostics);
    assert_eq!(w[0].message, "no_ip/no-ip: hardcoded");
    assert_eq!(a.index.file(w[0].loc.file).line_col(w[0].loc.start), (2, 7));

    // An error in the rule file is a W002 naming the file and line.
    std::fs::write(
        t.path().join("tools/no_ip.py"),
        "def rule(input):\n    return 1 / 0\n",
    )
    .unwrap();
    let a = run(t.path());
    let f = by_rule(&a, "W002");
    assert_eq!(f.len(), 1, "{:#?}", a.diagnostics);
    let text = format!(
        "{} {}",
        f[0].message,
        f[0].help.as_deref().unwrap_or_default()
    );
    assert!(text.contains("ZeroDivisionError"), "{text}");
}

#[test]
fn coverage_reports_untested_rules_unsent_files_and_untouched_nodes() {
    let out = r#"{"rules":[{"id":"a","summary":"A"},{"id":"b","summary":"B"}],"findings":[]}"#;
    let t = workspace(
        LAUNCH,
        "[[plugins]]\npath = \"x\"\nkinds = [\"manifest\"]\n",
        &printer(out),
    );
    let c = rosfix::plugin_kit::fixture_coverage(&t.path().join("tools/demo.wat"), t.path(), None)
        .unwrap();
    assert_eq!(c.declared, ["a", "b"]);
    assert_eq!(c.not_sent, ["pkg/launch/robot.launch.py"]);
    assert!(c.untouched_nodes.is_empty(), "LAUNCH starts no node");
}

#[test]
fn fix_snapshots_record_and_check_what_fixes_produce() {
    use rosfix::plugin_kit::{bless_fixed, check_fixed, run_fixture_with_fixes};
    let t = workspace(LAUNCH, "", &printer(IP_FIX));
    std::fs::remove_file(t.path().join("rosfix.toml")).unwrap();
    let module = t.path().join("tools/demo.wat");
    let (_, fixed) = run_fixture_with_fixes(&module, t.path(), None).unwrap();
    assert_eq!(fixed.len(), 1);
    assert!(fixed["pkg/launch/robot.launch.py"].contains("ip = '127.0.0.1'"));
    bless_fixed(t.path(), &fixed).unwrap();
    assert!(
        t.path()
            .join("expected.fixed/pkg/launch/robot.launch.py")
            .is_file()
    );
    // The snapshot is not analysed as part of the workspace, and matches.
    let (reported, again) = run_fixture_with_fixes(&module, t.path(), None).unwrap();
    assert_eq!(reported.iter().filter(|r| r.rule == "W001").count(), 1);
    assert!(check_fixed(t.path(), &again).is_empty());
    // A changed snapshot is reported.
    std::fs::write(
        t.path().join("expected.fixed/pkg/launch/robot.launch.py"),
        "other\n",
    )
    .unwrap();
    let problems = check_fixed(t.path(), &again);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("differs"), "{problems:?}");
}

#[test]
fn several_plugins_run_in_parallel_with_stable_results() {
    // More plugins than parallel workers, one of them failing.
    let mut toml = String::new();
    let t = workspace(LAUNCH, "", "");
    for i in 0..6 {
        let module = if i == 3 {
            "(module (func (export \"_start\") unreachable))".to_string()
        } else {
            printer(&format!(
                r#"{{"findings":[{{"path":"pkg/launch/robot.launch.py","line":2,"rule":"r","message":"from plugin {i}"}}]}}"#
            ))
        };
        std::fs::write(t.path().join(format!("tools/p{i}.wat")), module).unwrap();
        toml += &format!("[[plugins]]\npath = \"tools/p{i}.wat\"\ncache = false\n");
    }
    std::fs::write(t.path().join("rosfix.toml"), toml).unwrap();
    let messages = |a: &Analysis| -> Vec<String> {
        a.diagnostics
            .iter()
            .filter(|d| d.rule.starts_with('W'))
            .map(|d| format!("{} {}", d.rule, d.message))
            .collect()
    };
    let first = messages(&run(t.path()));
    let found: Vec<_> = first.iter().filter(|m| m.starts_with("W001")).collect();
    assert_eq!(found.len(), 5, "{first:#?}");
    for i in [0, 1, 2, 4, 5] {
        assert!(
            first
                .iter()
                .any(|m| m.ends_with(&format!("from plugin {i}")))
        );
    }
    assert_eq!(first.iter().filter(|m| m.starts_with("W002")).count(), 1);
    for _ in 0..3 {
        assert_eq!(messages(&run(t.path())), first);
    }
}

#[test]
fn precompile_compiles_a_module_or_says_why_not() {
    let t = workspace(LAUNCH, TOML, &printer(FINDING));
    rosfix::agents::plugins::precompile(&t.path().join("tools/demo.wat")).unwrap();
    let err = rosfix::agents::plugins::precompile(&t.path().join("tools/none.wasm")).unwrap_err();
    assert!(err.contains("none.wasm"), "{err}");
    std::fs::write(t.path().join("tools/bad.wat"), "(module (func").unwrap();
    assert!(rosfix::agents::plugins::precompile(&t.path().join("tools/bad.wat")).is_err());
}

#[test]
fn the_plugin_sandbox_contains_the_hostile_guest_suite() {
    // Tight limits keep the endless loops short; the guests are the same.
    let toml = format!("{TOML}fuel = 50000000\ntimeout_ms = 1000\n");
    let t = workspace(LAUNCH, &toml, &printer(FINDING));
    let config = Config::load_from_dir(t.path()).unwrap();
    let report = rosfix::agents::plugins::audit(Some(&config.plugins[0])).unwrap();
    assert!(report.findings.len() > 20, "{report}");
    let failed: Vec<&str> = report.failures().map(|f| f.id).collect();
    // Modules up to 64 MiB are accepted on purpose (see `plugin audit`).
    assert_eq!(failed, ["oversized-module"], "{report}");
}
