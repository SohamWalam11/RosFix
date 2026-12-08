# Changelog

Notable changes to rosfix. Releases up to 0.2.6 are described on the
[GitHub releases page](https://github.com/SohamWalam11/RosFix/releases).

## Unreleased

### Added

- **Rule plugins** (feature `plugins`, on in release builds): WebAssembly modules or
  components, Python rule files and JavaScript/TypeScript components run in a hostbound
  sandbox with fuel, time and memory limits. Findings are W001, failures W002 (naming the
  setting that fixes a hit limit), log lines W003. See [docs/PLUGINS.md](docs/PLUGINS.md).
- **Plugin commands:** `rosfix plugin add` (path, URL, GitHub release or the catalog,
  pinned by SHA-256; `--verify` checks GitHub build attestations), `pin`, `update`
  (`--check`), `list` (`--explain PLUGIN/RULE`), `search`, `input`, `install-runtime`
  (also precompiles the runtime), `profile` (per-phase times, fuel and memory against
  limits), and `audit` (runs the hostile-guest suite in the plugin sandbox).
- **Plugin authoring:** `rosfix plugin new` with graph, text, params and manifest templates
  in Rust, Python or JavaScript (`--lang js`); `plugin build`; `plugin test` with
  `# expect:` markers, `--bless`, `--watch`, `--coverage` and fix snapshots in
  `expected.fixed/`.
- **SDKs:** `rosfix-plugin` for Rust (crates/rosfix-plugin), Python (sdk/python) and
  JavaScript/TypeScript (sdk/js), with example plugins.
- **Custom rules** (`[[custom_rules]]` in rosfix.toml, W004): `pattern` (with `replace`
  fixes and `autofix`), `node_requires_param`, `node_forbids_param`, `topic_name`,
  `node_name`, `package_requires`, `package_requires_file`, `launch_requires_arg`,
  `topic_qos` and `param_range`, narrowed by `paths`, `packages` and `executables`.
- **Shared configurations:** `extends` in rosfix.toml (local files, `https://` and
  `github:` sources); `rosfix config fetch` and `rosfix config show`.
- **Plugin results are cached** by module, input and limits (in memory and under the cache
  directory); `cache = false` on an entry turns it off. Plugins run in parallel, at most
  four at a time, with findings in configuration order.
- **Language server:** hover explains the finding under the cursor; code lenses on
  `[[plugins]]` entries show each plugin's last result; findings update when a plugin file
  or rosfix.toml changes.
- **SARIF:** every rule links its section of the generated [docs/RULES.md](docs/RULES.md);
  plugin rules carry the link they declare and their sandbox provenance (module hash,
  pin, limits, cache).
- **GitHub Action:** `plugins: "true"` fetches shared configurations, installs the Python
  runtime when a `.py` plugin is listed and caches plugin results.
- `rosfix why`, `rosfix diff`, `--since REV`, `fix --patch-dir`, research references in
  `--explain` and `--online`.
- E004: cross-node service deadlock.
- `rosfix model list` and `rosfix model pull`.

### Changed

- In SARIF, plugin findings use the plugin's rule (`plugin/rule`) as `ruleId` instead of
  `W001`, so code scanning groups them per plugin rule. Existing W001 alerts are closed and
  reopened under the new ids once. `properties.rosfixRule` still says `W001`.
- Local knowledge packs come from each package's release tag instead of the branch head.

### Fixed

- The mutation benchmark reports a finding's own safe fix separately from the rankers.
