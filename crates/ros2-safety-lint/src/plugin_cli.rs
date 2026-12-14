//! `rosfix plugin …`: the command-line side of rule plugins.

use clap::{Subcommand, ValueEnum};
use rosfix::config::Config;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Subcommand)]
pub enum PluginCmd {
    /// Add a plugin to this workspace: a .wasm/.py path, an https:// URL,
    /// github:OWNER/REPO@TAG/ASSET, or a name from the catalog. It is stored in tools/ and
    /// added to rosfix.toml pinned to its SHA-256.
    Add {
        /// What to add
        source: String,
        /// Name shown in findings [default: the file name]
        #[arg(long)]
        name: Option<String>,
        /// Require a valid GitHub build attestation (checked with `gh attestation verify`);
        /// always on for catalog entries marked `attested`
        #[arg(long)]
        verify: bool,
        /// Workspace
        #[arg(long, short = 'C', default_value = ".")]
        workspace: PathBuf,
    },
    /// List the configured plugins: whether each runs, its rules, findings, time and fuel
    List {
        /// Workspace
        #[arg(default_value = ".")]
        workspace: PathBuf,
        /// Explain one plugin rule, as PLUGIN/RULE
        #[arg(long)]
        explain: Option<String>,
    },
    /// Run plugins several times and show where their time goes and how close they come
    /// to their limits
    Profile {
        /// Plugin names [default: all]
        names: Vec<String>,
        /// Runs per plugin
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..=100))]
        runs: u32,
        /// Workspace
        #[arg(long, short = 'C', default_value = ".")]
        workspace: PathBuf,
    },
    /// Run hostile WebAssembly guests (endless loops, memory and stack bombs, denied
    /// imports, ...) in the plugin sandbox and check that each one is stopped
    Audit {
        /// Use the limits of this configured plugin instead of the defaults
        #[arg(long)]
        plugin: Option<String>,
        /// Workspace (for --plugin)
        #[arg(long, short = 'C', default_value = ".")]
        workspace: PathBuf,
    },
    /// Set `sha256` for plugins to the hash of their file as it is now
    Pin {
        /// Plugin names [default: all]
        names: Vec<String>,
        /// Workspace
        #[arg(long, short = 'C', default_value = ".")]
        workspace: PathBuf,
    },
    /// Fetch plugins again from where `plugin add` got them, and re-pin the ones that changed
    Update {
        /// Plugin names [default: all with a recorded source]
        names: Vec<String>,
        /// Only report what would change
        #[arg(long)]
        check: bool,
        /// Require a valid GitHub build attestation for every download
        #[arg(long)]
        verify: bool,
        /// Workspace
        #[arg(long, short = 'C', default_value = ".")]
        workspace: PathBuf,
    },
    /// Search the plugin catalog
    Search {
        /// Words that must all appear in the name or description (none: list all)
        words: Vec<String>,
    },
    /// Download the Python runtime that runs .py plugins (once per rosfix version)
    InstallRuntime,
    /// Print the JSON input a plugin receives on this workspace
    Input {
        /// Workspace
        #[arg(default_value = ".")]
        workspace: PathBuf,
        /// A configured plugin (its options, kinds and include apply) [default: the first]
        #[arg(long)]
        plugin: Option<String>,
        /// Also send parsed `params` and/or `manifests` (without a configured plugin)
        #[arg(long, value_delimiter = ',')]
        include: Vec<String>,
    },
    /// Create a plugin project: a working rule, unit tests and a fixture workspace
    New {
        /// Plugin name: a-z, 0-9, `_`, `-`, starting with a letter
        name: String,
        /// Language
        #[arg(long, value_enum, default_value_t = PluginLang::Rust)]
        lang: PluginLang,
        /// Starter rule: graph (launched nodes), text (file contents), params (parameter
        /// files) or manifest (package.xml)
        #[arg(long, default_value = "graph", value_parser = clap::builder::PossibleValuesParser::new(rosfix::plugin_kit::Template::NAMES))]
        template: String,
        /// Directory to create [default: ./NAME]
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Use a local SDK checkout (crates/rosfix-plugin, sdk/python or sdk/js) instead of
        /// the published one
        #[arg(long)]
        sdk: Option<PathBuf>,
    },
    /// Build a plugin project (Rust: wasm32-wasip1; Python: a component via componentize-py;
    /// JavaScript: a component via esbuild and jco)
    Build {
        /// Project directory
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Run a plugin on fixture workspaces and check what it reports against
    /// `# expect: RULE` markers in the fixture files and/or FIXTURE/expected.txt
    Test {
        /// The plugin: a .wasm, a .py, or a project directory (built first)
        module: PathBuf,
        /// Fixture workspace directories
        #[arg(required = true)]
        fixtures: Vec<PathBuf>,
        /// Record the current output in FIXTURE/expected.txt instead of comparing
        #[arg(long)]
        bless: bool,
        /// Recorded output file, for a single fixture [default: FIXTURE/expected.txt]
        #[arg(long)]
        expect: Option<PathBuf>,
        /// Re-run (and rebuild a project) whenever the plugin or a fixture changes
        #[arg(long)]
        watch: bool,
        /// Python runtime component for a .py plugin [default: the installed one]
        #[arg(long)]
        runtime: Option<PathBuf>,
        /// Also report what the fixtures leave untested: declared rules without an
        /// `expect:` case, files the plugin is not sent, launched nodes no finding touches
        #[arg(long)]
        coverage: bool,
    },
}

#[derive(Copy, Clone, PartialEq, Eq, ValueEnum)]
pub enum PluginLang {
    Rust,
    Python,
    /// JavaScript or TypeScript, built into a component with jco
    Js,
}

pub fn run(cmd: PluginCmd) -> Result<ExitCode, String> {
    match cmd {
        PluginCmd::New {
            name,
            lang,
            template,
            dir,
            sdk,
        } => new(&name, lang, &template, dir, sdk),
        PluginCmd::Build { dir } => {
            let out = rosfix::plugin_kit::build(&dir)?;
            println!("Built {}", out.display());
            Ok(ExitCode::SUCCESS)
        }
        other => with_plugins(other),
    }
}

fn new(
    name: &str,
    lang: PluginLang,
    template: &str,
    dir: Option<PathBuf>,
    sdk: Option<PathBuf>,
) -> Result<ExitCode, String> {
    use rosfix::plugin_kit::{Lang, Sdk, Template, create};
    let dir = dir.unwrap_or_else(|| PathBuf::from(name));
    let sdk = match sdk {
        Some(p) if p.is_dir() => {
            Sdk::Path(std::path::absolute(&p).map_err(|e| format!("{}: {e}", p.display()))?)
        }
        Some(p) => return Err(format!("{} is not a directory", p.display())),
        None => Sdk::Published,
    };
    let lang = match lang {
        PluginLang::Rust => Lang::Rust,
        PluginLang::Python => Lang::Python,
        PluginLang::Js => Lang::Js,
    };
    let tmpl = Template::parse(template).ok_or_else(|| format!("unknown template `{template}`"))?;
    let files = create(&dir, name, lang, tmpl, &sdk)?;
    println!("Created {}:", dir.display());
    for f in files.iter().filter(|f| !f.starts_with("wit/deps/")) {
        println!("  {f}");
    }
    println!("Next: see {}", dir.join("README.md").display());
    Ok(ExitCode::SUCCESS)
}

#[cfg(not(feature = "plugins"))]
fn with_plugins(_: PluginCmd) -> Result<ExitCode, String> {
    Err("this rosfix was built without the `plugins` feature \
         (install with `cargo install rosfix --features plugins`, or use a release binary)"
        .into())
}

#[cfg(feature = "plugins")]
fn with_plugins(cmd: PluginCmd) -> Result<ExitCode, String> {
    match cmd {
        PluginCmd::Add {
            source,
            name,
            verify,
            workspace,
        } => {
            let a = rosfix::plugin_manage::add(&workspace, &source, name.as_deref(), verify)?;
            println!(
                "Added plugin `{}`: {} (sha256 {}…) to {}",
                a.name,
                a.path,
                &a.sha256[..12],
                workspace.join("rosfix.toml").display()
            );
            for n in a.notes {
                println!("note: {n}");
            }
            Ok(ExitCode::SUCCESS)
        }
        PluginCmd::Pin { names, workspace } => {
            for (name, path, sha) in rosfix::plugin_manage::pin(&workspace, &names)? {
                println!("{name}: {path} sha256 = {sha}");
            }
            Ok(ExitCode::SUCCESS)
        }
        PluginCmd::Update {
            names,
            check,
            verify,
            workspace,
        } => {
            use rosfix::plugin_manage::Update;
            let mut changed = 0;
            for (name, u) in rosfix::plugin_manage::update(&workspace, &names, check, verify)? {
                match u {
                    Update::Current => println!("{name}: up to date"),
                    Update::NoSource => {
                        println!("{name}: no `source` recorded (added from a local file); skipped")
                    }
                    Update::Changed { old, new } => {
                        changed += 1;
                        let old = if old.is_empty() {
                            "missing"
                        } else {
                            &old[..12]
                        };
                        let verb = if check { "would update" } else { "updated" };
                        println!("{name}: {verb} ({old}… -> {}…)", &new[..12]);
                    }
                }
            }
            // `--check` fails when something is out of date, for CI.
            Ok(if check && changed > 0 {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        PluginCmd::Search { words } => {
            let index = rosfix::plugin_manage::load_index()?;
            let hits = rosfix::plugin_manage::search(&index, &words.join(" "));
            if hits.is_empty() {
                println!("no plugin in the catalog matches");
            }
            for e in hits {
                println!("{}\n    {}", e.name, e.description);
                if let Some(h) = &e.homepage {
                    println!("    {h}");
                }
            }
            println!("\nInstall one with `rosfix plugin add <name>`.");
            Ok(ExitCode::SUCCESS)
        }
        PluginCmd::InstallRuntime => {
            println!("{}", rosfix::plugin_runtime::install()?);
            Ok(ExitCode::SUCCESS)
        }
        PluginCmd::Input {
            workspace,
            plugin,
            include,
        } => input(&workspace, plugin.as_deref(), &include),
        PluginCmd::List { workspace, explain } => list(&workspace, explain.as_deref()),
        PluginCmd::Audit { plugin, workspace } => {
            let config;
            let spec = match &plugin {
                Some(name) => {
                    config = Config::load_from_dir(&workspace)?;
                    Some(
                        config
                            .plugins
                            .iter()
                            .find(|p| &p.name == name)
                            .ok_or_else(|| format!("no plugin named `{name}` in rosfix.toml"))?,
                    )
                }
                None => None,
            };
            let report = rosfix::agents::plugins::audit(spec)?;
            println!("{report}");
            // rosfix accepts modules up to 64 MiB on purpose (a componentize-py plugin is
            // about 19 MiB), so a large module compiling is a cost, not an escape.
            const ACCEPTED: &[(&str, &str)] = &[(
                "oversized-module",
                concat!(
                    "rosfix accepts modules up to 64 MiB (componentize-py plugins are about ",
                    "19 MiB); compiling one takes time but gives it no access (see Limits in ",
                    "docs/PLUGINS.md)"
                ),
            )];
            let mut failed = 0;
            for f in report.failures() {
                match ACCEPTED.iter().find(|(id, _)| *id == f.id) {
                    Some((id, why)) => println!("accepted: {id}: {why}"),
                    None => failed += 1,
                }
            }
            Ok(if failed == 0 {
                ExitCode::SUCCESS
            } else {
                println!("{failed} hostile guest(s) were NOT contained by the plugin sandbox");
                ExitCode::from(1)
            })
        }
        PluginCmd::Profile {
            names,
            runs,
            workspace,
        } => profile(&workspace, &names, runs),
        PluginCmd::Test {
            module,
            fixtures,
            bless,
            expect,
            watch,
            runtime,
            coverage,
        } => {
            if expect.is_some() && fixtures.len() != 1 {
                return Err("--expect needs exactly one fixture".into());
            }
            let opts = TestOpts {
                bless,
                expect,
                runtime,
                coverage,
            };
            if watch {
                watch_tests(&module, &fixtures, &opts)
            } else {
                test_once(&module, &fixtures, &opts)
            }
        }
        PluginCmd::New { .. } | PluginCmd::Build { .. } => unreachable!("handled in run"),
    }
}

/// The workspace analysed for its index and launch graph only (no rule agents run).
#[cfg(feature = "plugins")]
fn index_only(root: &Path, config: &Config) -> rosfix::engine::Analysis {
    let opts = rosfix::engine::Options {
        agents: Some(vec!["core".into()]),
        ..Default::default()
    };
    rosfix::engine::analyze(root, config, &opts)
}

#[cfg(feature = "plugins")]
fn input(root: &Path, plugin: Option<&str>, include: &[String]) -> Result<ExitCode, String> {
    use rosfix::config::{RawConfig, RawPlugin};
    let toml_path = root.join("rosfix.toml");
    let mut raw: RawConfig = if toml_path.is_file() {
        rosfix::config::extends::load(&toml_path)?
            .try_into()
            .map_err(|e| format!("rosfix.toml: {e}"))?
    } else {
        RawConfig::default()
    };
    let chosen = match plugin {
        Some(n) => {
            let config = Config::from_raw(raw.clone(), None)?;
            let i = config
                .plugins
                .iter()
                .position(|p| p.name == n)
                .ok_or_else(|| format!("no plugin named `{n}` in rosfix.toml"))?;
            Some(i)
        }
        None if !raw.plugins.is_empty() && include.is_empty() => Some(0),
        None => None,
    };
    let index = match chosen {
        Some(i) => i,
        None => {
            // No configured plugin: describe a plugin that receives everything.
            raw.plugins.push(RawPlugin {
                path: "plugin.wasm".into(),
                include: include.to_vec(),
                ..Default::default()
            });
            raw.plugins.len() - 1
        }
    };
    let config = Config::from_raw(raw, Some(root.join("rosfix.toml").display().to_string()))?;
    let a = index_only(root, &config);
    let cx = rosfix::agents::Context {
        ix: &a.index,
        graph: &a.graph,
        config: &config,
    };
    println!(
        "{}",
        rosfix::agents::plugins::input_json(&cx, &config.plugins[index])?
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(feature = "plugins")]
fn profile(root: &Path, names: &[String], runs: u32) -> Result<ExitCode, String> {
    use rosfix::agents::plugins::RunStats;
    let config = Config::load_from_dir(root)?;
    for n in names {
        if !config.plugins.iter().any(|p| &p.name == n) {
            return Err(format!("no plugin named `{n}` in rosfix.toml"));
        }
    }
    let started = std::time::Instant::now();
    let a = index_only(root, &config);
    println!(
        "workspace: {} file(s) indexed in {} ms (once, shared by all plugins)",
        a.index.sources.files.len(),
        started.elapsed().as_millis()
    );
    let cx = rosfix::agents::Context {
        ix: &a.index,
        graph: &a.graph,
        config: &config,
    };
    let mut broken = false;
    let chosen = config
        .plugins
        .iter()
        .filter(|p| names.is_empty() || names.contains(&p.name));
    for spec in chosen {
        let mut all: Vec<RunStats> = Vec::new();
        for _ in 0..runs {
            match rosfix::agents::plugins::run_with_stats(&cx, spec) {
                (_, Some(s)) => all.push(s),
                (diags, None) => {
                    let failure = diags.iter().find(|d| d.rule == "W002");
                    let why = failure.map_or("it did not run", |d| d.message.as_str());
                    println!("{}: FAILED: {why}", spec.name);
                    for l in failure
                        .and_then(|d| d.help.as_deref())
                        .unwrap_or("")
                        .lines()
                    {
                        println!("  {l}");
                    }
                    broken = true;
                    break;
                }
            }
        }
        let Some(first) = all.first() else { continue };
        let kind = if spec.is_script() {
            "Python"
        } else {
            "WebAssembly"
        };
        println!(
            "\n{}  ({kind}, {} run(s); times are min / median / max)",
            spec.name,
            all.len()
        );
        let times = |f: fn(&RunStats) -> u128| {
            let mut v: Vec<u128> = all.iter().map(f).collect();
            v.sort_unstable();
            format!("{} / {} / {} ms", v[0], v[v.len() / 2], v[v.len() - 1])
        };
        let max = |f: fn(&RunStats) -> u64| all.iter().map(f).max().unwrap_or(0);
        println!(
            "  input    {:<22} {} sent",
            times(|s| s.prepare_ms),
            bytes(first.input_bytes as u64)
        );
        let later = all.iter().skip(1).map(|s| s.load_ms).max();
        match later {
            Some(l) => println!(
                "  load     {} ms first run, at most {l} ms after (compiled once per process)",
                first.load_ms
            ),
            None => println!("  load     {} ms", first.load_ms),
        }
        let run_max = max(|s| s.elapsed_ms as u64);
        println!(
            "  run      {:<22} {}",
            times(|s| s.elapsed_ms),
            share(run_max, first.timeout_ms, "timeout", "ms")
        );
        println!(
            "  output   {:<22} {}, {} finding(s)",
            times(|s| s.report_ms),
            bytes(first.output_bytes as u64),
            first.findings
        );
        let fuel = max(|s| s.fuel_used);
        println!("  fuel     {}", share(fuel, first.fuel_limit, "limit", ""));
        let memory = max(|s| s.peak_memory);
        println!(
            "  memory   {} of {} ({:.1}%)",
            bytes(memory),
            bytes(first.memory_limit),
            percent(memory, first.memory_limit)
        );
        // Suggest a limit with 2x headroom for whatever is past half of its limit.
        let mut tips = Vec::new();
        if percent(fuel, first.fuel_limit) > 50.0 {
            tips.push(format!("fuel = {}", fuel.saturating_mul(2)));
        }
        if percent(run_max, first.timeout_ms) > 50.0 {
            tips.push(format!("timeout_ms = {}", (run_max * 2).min(600_000)));
        }
        if percent(memory, first.memory_limit) > 50.0 {
            tips.push(format!("memory_mb = {}", (memory * 2).div_ceil(1 << 20)));
        }
        if !tips.is_empty() {
            println!(
                "  tip: close to a limit on this workspace; a larger one may need {} on its entry",
                tips.join(", ")
            );
        }
    }
    Ok(if broken {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(feature = "plugins")]
fn percent(used: u64, limit: u64) -> f64 {
    used as f64 * 100.0 / limit.max(1) as f64
}

#[cfg(feature = "plugins")]
fn share(used: u64, limit: u64, what: &str, unit: &str) -> String {
    let unit = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    format!(
        "{used}{unit} of {what} {limit}{unit} ({:.1}%)",
        percent(used, limit)
    )
}

#[cfg(feature = "plugins")]
fn bytes(n: u64) -> String {
    match n {
        n if n >= 1 << 20 => format!("{:.1} MiB", n as f64 / (1u64 << 20) as f64),
        n if n >= 1 << 10 => format!("{:.1} KiB", n as f64 / 1024.0),
        n => format!("{n} B"),
    }
}

#[cfg(feature = "plugins")]
fn list(root: &Path, explain: Option<&str>) -> Result<ExitCode, String> {
    let config = Config::load_from_dir(root)?;
    if config.plugins.is_empty() {
        println!(
            "No plugins in rosfix.toml. Add one with `rosfix plugin add <source>`, or find one with `rosfix plugin search`."
        );
        return Ok(ExitCode::SUCCESS);
    }
    let a = index_only(root, &config);
    let cx = rosfix::agents::Context {
        ix: &a.index,
        graph: &a.graph,
        config: &config,
    };
    if let Some(target) = explain {
        let (plugin, rule) = target
            .split_once('/')
            .ok_or("--explain takes PLUGIN/RULE, as shown in findings")?;
        let spec = config
            .plugins
            .iter()
            .find(|p| p.name == plugin)
            .ok_or_else(|| format!("no plugin named `{plugin}`"))?;
        let (diags, stats) = rosfix::agents::plugins::run_with_stats(&cx, spec);
        let stats = stats.ok_or_else(|| {
            let why = diags
                .first()
                .map_or(String::new(), |d| format!(": {}", d.message));
            format!("plugin `{plugin}` did not run{why}")
        })?;
        let r = stats.rules.iter().find(|r| r.id == rule).ok_or_else(|| {
            if stats.rules.is_empty() {
                format!("plugin `{plugin}` declares no rules (it can still report `{rule}`)")
            } else {
                format!("plugin `{plugin}` declares no rule `{rule}`")
            }
        })?;
        println!("{plugin}/{}: {}", r.id, r.summary);
        let sev = spec
            .rule_settings
            .iter()
            .find(|(id, _)| id == rule)
            .map(|(_, s)| format!("{s:?} (set in rosfix.toml)"))
            .or_else(|| r.severity.map(|s| format!("{} (declared)", s.as_str())))
            .unwrap_or_else(|| "warning (default)".into());
        println!("severity: {sev}");
        if let Some(u) = &r.url {
            println!("more: {u}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    let mut broken = false;
    for spec in &config.plugins {
        let pinned = if spec.sha256.is_some() {
            "pinned"
        } else {
            "not pinned"
        };
        let what = if spec.is_script() {
            "Python"
        } else {
            "WebAssembly"
        };
        println!("{}  {}  ({what}, {pinned})", spec.name, spec.path);
        let (diags, stats) = rosfix::agents::plugins::run_with_stats(&cx, spec);
        match stats {
            Some(s) => {
                println!(
                    "    ok: {} finding(s), {} ms, fuel {} of {} ({:.1}%)",
                    s.findings,
                    s.elapsed_ms,
                    s.fuel_used,
                    s.fuel_limit,
                    s.fuel_used as f64 * 100.0 / s.fuel_limit.max(1) as f64
                );
                for r in &s.rules {
                    let sev = r.severity.map_or("warning", |s| s.as_str());
                    println!("    rule {}/{} [{sev}]: {}", spec.name, r.id, r.summary);
                }
            }
            None => {
                broken = true;
                for d in diags.iter().filter(|d| d.rule == "W002") {
                    println!("    FAILED: {}", d.message);
                    if let Some(h) = &d.help {
                        for l in h.lines() {
                            println!("      {l}");
                        }
                    }
                }
            }
        }
        if spec.sha256.is_none() {
            println!(
                "    tip: `rosfix plugin pin {}` records its hash",
                spec.name
            );
        }
    }
    Ok(if broken {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(feature = "plugins")]
struct TestOpts {
    bless: bool,
    expect: Option<PathBuf>,
    runtime: Option<PathBuf>,
    coverage: bool,
}

/// A module file as given, or a project directory built (Rust) or resolved to rule.py.
#[cfg(feature = "plugins")]
fn resolve_module(module: &Path) -> Result<PathBuf, String> {
    if module.is_dir() {
        rosfix::plugin_kit::module_for_test(module)
    } else {
        Ok(module.to_path_buf())
    }
}

#[cfg(feature = "plugins")]
fn test_once(module: &Path, fixtures: &[PathBuf], o: &TestOpts) -> Result<ExitCode, String> {
    let module = resolve_module(module)?;
    let mut failed = false;
    for f in fixtures {
        failed |= !test_fixture(&module, f, o)?;
    }
    if o.coverage {
        print_coverage(&module, fixtures, o)?;
    }
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Runs one fixture; true when it passed.
#[cfg(feature = "plugins")]
fn test_fixture(module: &Path, fixture: &Path, o: &TestOpts) -> Result<bool, String> {
    use rosfix::plugin_kit::{
        EXPECTED_FILE, FIXED_DIR, bless_fixed, check_expectations, check_fixed, difference,
        expectations, run_fixture_with_fixes,
    };
    let (reported, fixed) = run_fixture_with_fixes(module, fixture, o.runtime.as_deref())?;
    let has_snapshot = fixture.join(FIXED_DIR).is_dir();
    let lines: Vec<String> = reported.iter().map(|r| r.line()).collect();
    let expect_file = o
        .expect
        .clone()
        .unwrap_or_else(|| fixture.join(EXPECTED_FILE));
    let label = fixture.display();
    if o.bless {
        let mut body = lines.join("\n");
        if !body.is_empty() {
            body.push('\n');
        }
        std::fs::write(&expect_file, body)
            .map_err(|e| format!("{}: {e}", expect_file.display()))?;
        println!(
            "{label}: wrote {} line(s) to {}",
            lines.len(),
            expect_file.display()
        );
        // Fixes are snapshotted too, once a fixture has proposed any.
        if !fixed.is_empty() || has_snapshot {
            bless_fixed(fixture, &fixed)?;
            println!(
                "{label}: wrote {} fixed file(s) to {}",
                fixed.len(),
                fixture.join(FIXED_DIR).display()
            );
        }
        return Ok(true);
    }
    let markers = expectations(fixture);
    let recorded = std::fs::read_to_string(&expect_file).ok();
    if markers.is_empty() && recorded.is_none() && !has_snapshot {
        for l in &lines {
            println!("  {l}");
        }
        println!(
            "{label}: nothing to compare with; mark expected findings with `# expect: RULE` \
             comments, or record the output above with --bless"
        );
        return Ok(false);
    }
    let mut problems = Vec::new();
    if !markers.is_empty() {
        problems.extend(check_expectations(&markers, &reported));
    }
    if let Some(text) = recorded {
        let expected: Vec<String> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect();
        problems.extend(difference(&expected, &lines));
    }
    if has_snapshot {
        problems.extend(check_fixed(fixture, &fixed));
    }
    if problems.is_empty() {
        let w001 = reported.iter().filter(|r| r.rule == "W001").count();
        println!("{label}: ok ({w001} finding(s) as expected)");
        Ok(true)
    } else {
        println!("{label}: FAILED");
        for p in problems {
            println!("  {p}");
        }
        for r in reported.iter().filter(|r| r.rule == "W003") {
            println!("  log: {}", r.message);
        }
        Ok(false)
    }
}

/// `--coverage`: what the fixtures, together, leave untested.
#[cfg(feature = "plugins")]
fn print_coverage(module: &Path, fixtures: &[PathBuf], o: &TestOpts) -> Result<(), String> {
    use rosfix::plugin_kit::{expectations, fixture_coverage};
    let mut declared: Vec<String> = Vec::new();
    let mut expected: std::collections::BTreeMap<String, usize> = Default::default();
    let mut gaps = Vec::new();
    for f in fixtures {
        let c = fixture_coverage(module, f, o.runtime.as_deref())?;
        for r in c.declared {
            if !declared.contains(&r) {
                declared.push(r);
            }
        }
        for e in expectations(f) {
            *expected.entry(e.rule).or_default() += 1;
        }
        let label = f.display();
        for p in c.not_sent {
            gaps.push(format!(
                "{label}: {p} is not sent to the plugin (`kinds`), so nothing there can be found"
            ));
        }
        for n in c.untouched_nodes {
            gaps.push(format!("{label}: no finding on launched node {n}"));
        }
    }
    println!("coverage:");
    for r in &declared {
        match expected.get(r) {
            Some(n) => println!("  rule {r}: {n} expected case(s)"),
            None => println!("  rule {r}: NOT TESTED; add `# expect: {r}` where it should fire"),
        }
    }
    if declared.is_empty() {
        for (r, n) in &expected {
            println!("  rule {r}: {n} expected case(s) (the plugin declares no rules)");
        }
    }
    for g in gaps {
        println!("  {g}");
    }
    Ok(())
}

#[cfg(feature = "plugins")]
fn watch_tests(module: &Path, fixtures: &[PathBuf], o: &TestOpts) -> Result<ExitCode, String> {
    let mut watched: Vec<&Path> = vec![module];
    watched.extend(fixtures.iter().map(PathBuf::as_path));
    let mut last = None;
    loop {
        let now = rosfix::plugin_kit::newest_change(&watched);
        if now != last {
            println!("--- running tests (Ctrl-C to stop)");
            if let Err(e) = test_once(module, fixtures, o) {
                println!("error: {e}");
            }
            // The build itself writes into the project; start watching after it.
            last = rosfix::plugin_kit::newest_change(&watched);
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

#[derive(Subcommand)]
pub enum ConfigCmd {
    /// Download the shared configurations rosfix.toml extends from the web (`https://` or
    /// `github:` entries in `extends`) into the cache; run again to pick up changes
    Fetch {
        /// Workspace
        #[arg(default_value = ".")]
        workspace: PathBuf,
    },
    /// Print the configuration in effect: rosfix.toml with every `extends` applied
    Show {
        /// Workspace
        #[arg(default_value = ".")]
        workspace: PathBuf,
    },
}

pub fn run_config(cmd: ConfigCmd) -> Result<ExitCode, String> {
    use rosfix::config::extends;
    match cmd {
        ConfigCmd::Show { workspace } => {
            let path = workspace.join("rosfix.toml");
            let merged = extends::load(&path)?;
            print!(
                "{}",
                toml::to_string_pretty(&merged).map_err(|e| e.to_string())?
            );
            Ok(ExitCode::SUCCESS)
        }
        ConfigCmd::Fetch { workspace } => {
            let path = workspace.join("rosfix.toml");
            let mut queue = extends::remote_bases(&path)?;
            if queue.is_empty() {
                println!("rosfix.toml extends no shared configuration from the web");
                return Ok(ExitCode::SUCCESS);
            }
            let mut done: Vec<String> = Vec::new();
            while let Some(url) = queue.pop() {
                if done.contains(&url) {
                    continue;
                }
                let dest =
                    extends::cache_path(&url).ok_or("no cache directory (set ROSFIX_CACHE_DIR)")?;
                fetch_config(&url, &dest)?;
                println!("fetched {url}");
                // A shared configuration may build on further ones.
                let text = std::fs::read_to_string(&dest).map_err(|e| e.to_string())?;
                let table: toml::Table =
                    toml::from_str(&text).map_err(|e| format!("{url}: {e}"))?;
                let more: Vec<String> = match table.get("extends") {
                    Some(toml::Value::String(s)) => vec![s.clone()],
                    Some(toml::Value::Array(a)) => a
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                    _ => Vec::new(),
                };
                for m in more {
                    if let Some(u) = extends::remote_url(&m)? {
                        queue.push(u);
                    }
                }
                done.push(url);
            }
            // Load it as analysis will, so a broken shared file is reported now.
            Config::load_from_dir(&workspace)?;
            println!(
                "rosfix.toml and its {} shared configuration(s) load cleanly",
                done.len()
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// Downloads a shared configuration (at most 1 MiB) through the download helper.
fn fetch_config(url: &str, dest: &Path) -> Result<(), String> {
    use rosfix::assist::online::{FetchRequest, FileRequest, run_helper};
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let req = FetchRequest {
        files: vec![FileRequest {
            url: url.to_string(),
            dest: dest.to_path_buf(),
            max_bytes: 1024 * 1024,
            user_url: true,
        }],
        ..Default::default()
    };
    let resp = run_helper(&req, std::time::Duration::from_secs(120))?;
    match resp.files.get(url) {
        Some(r) if r.error.is_none() => Ok(()),
        Some(r) => Err(format!("{url}: {}", r.error.clone().unwrap_or_default())),
        None => Err(format!("{url}: {}", resp.errors.join("; "))),
    }
}
