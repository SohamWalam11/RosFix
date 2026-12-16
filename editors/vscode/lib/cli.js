// Parsing and argument helpers for the rosfix command line. No VS Code API here, so these
// run under plain Node in the unit tests.
'use strict';

/** The version in `rosfix --version` output ("rosfix 0.2.9"), or null. */
function parseVersion(text) {
  const m = /rosfix\S*\s+v?(\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)/.exec(text || '');
  return m ? m[1] : null;
}

/** -1, 0 or 1. Pre-releases sort before their release (0.3.0-dev < 0.3.0). */
function compareVersions(a, b) {
  const split = (v) => {
    const [core, pre] = String(v).split('-', 2);
    return { nums: core.split('.').map((n) => parseInt(n, 10) || 0), pre };
  };
  const x = split(a);
  const y = split(b);
  for (let i = 0; i < 3; i++) {
    const d = (x.nums[i] || 0) - (y.nums[i] || 0);
    if (d) return Math.sign(d);
  }
  if (x.pre === y.pre) return 0;
  if (!x.pre) return 1;
  if (!y.pre) return -1;
  return x.pre < y.pre ? -1 : 1;
}

/** The subcommands listed under "Commands:" in `rosfix --help`. */
function parseCommands(help) {
  const out = new Set();
  let inside = false;
  for (const line of String(help || '').split(/\r?\n/)) {
    if (/^Commands:/.test(line)) {
      inside = true;
      continue;
    }
    if (inside) {
      if (!line.trim()) continue;
      const m = /^ {2}([a-z][a-z0-9-]*)(\s{2,}|$)/.exec(line);
      if (m) out.add(m[1]);
      else if (!/^ {4,}/.test(line)) break; // the next section
    }
  }
  return out;
}

/** `rosfix rules` lines: id, agent, severity, name. */
function parseRules(text) {
  const rules = [];
  for (const line of String(text || '').split(/\r?\n/)) {
    const m = /^([A-Z]{1,2}\d{3})\s+(\S+)\s+(error|warning|info)\s+(\S+)/.exec(line);
    if (m) rules.push({ id: m[1], agent: m[2], severity: m[3], name: m[4] });
  }
  return rules;
}

/** The unified diff in `rosfix fix` output: everything from the first `--- a/` line. */
function diffOf(fixOutput) {
  const text = String(fixOutput || '');
  const i = text.search(/^--- a\//m);
  return i < 0 ? '' : text.slice(i);
}

/** The files a unified diff changes. */
function filesOfDiff(diff) {
  const files = [];
  for (const m of String(diff || '').matchAll(/^\+\+\+ b\/(.+)$/gm)) files.push(m[1].trim());
  return files;
}

/** Node names in `rosfix graph --format json`, sorted and unique. */
function nodesOfGraph(json) {
  const names = new Set();
  for (const g of (json && json.graphs) || []) {
    for (const n of g.nodes || []) if (n && n.name) names.add(n.name);
  }
  return [...names].sort();
}

/** Parameter names in `rosfix why --format json`. */
function paramsOfWhy(json) {
  const names = new Set();
  for (const node of Array.isArray(json) ? json : []) {
    for (const p of node.params || []) if (p && p.name) names.add(p.name);
  }
  return [...names].sort();
}

/**
 * Options for analysis commands from the settings: `rosfix.extraArgs` first, then
 * `rosfix.distro` unless extraArgs already names a distribution.
 */
function analysisArgs(settings) {
  const extra = Array.isArray(settings.extraArgs) ? settings.extraArgs.map(String) : [];
  const args = [...extra];
  if (settings.distro && !extra.includes('--distro')) args.push('--distro', settings.distro);
  return args;
}

/** Only the options named in `keep` (each with its value) from an argument list. */
function onlyOptions(args, keep) {
  const out = [];
  for (let i = 0; i < args.length; i++) {
    const [flag, inline] = String(args[i]).split('=', 2);
    if (!keep.includes(flag)) continue;
    if (inline !== undefined) out.push(args[i]);
    else if (i + 1 < args.length) out.push(args[i], args[++i]);
  }
  return out;
}

/** Errors, warnings and notes among diagnostics from rosfix (VS Code severities 0, 1, 2+). */
function countDiagnostics(diagnostics) {
  const c = { errors: 0, warnings: 0, notes: 0 };
  for (const d of diagnostics) {
    if (d.source !== 'rosfix') continue;
    if (d.severity === 0) c.errors++;
    else if (d.severity === 1) c.warnings++;
    else c.notes++;
  }
  return c;
}

/** The rule id of a rosfix diagnostic (`code` is a string or `{ value }`), or null. */
function ruleOf(diagnostic) {
  if (!diagnostic || diagnostic.source !== 'rosfix') return null;
  const code = diagnostic.code && typeof diagnostic.code === 'object' ? diagnostic.code.value : diagnostic.code;
  return typeof code === 'string' && /^[A-Z]{1,2}\d{3}$/.test(code) ? code : null;
}

/** Commands of the extension that need a rosfix subcommand, and which one. */
const NEEDS = {
  'rosfix.fixAll': 'fix',
  'rosfix.explainRule': 'explain',
  'rosfix.why': 'why',
  'rosfix.graph': 'graph',
  'rosfix.report': 'report',
  'rosfix.dashboard': 'dashboard',
  'rosfix.migrate': 'migrate',
  'rosfix.triage': 'triage',
  'rosfix.doctor': 'doctor',
  'rosfix.status': 'status',
  'rosfix.init': 'init',
};

/** The install or update command for a package manager. */
function installCommand(tool) {
  return tool === 'cargo' ? 'cargo install rosfix' : 'python -m pip install --upgrade rosfix';
}

module.exports = {
  parseVersion,
  compareVersions,
  parseCommands,
  parseRules,
  diffOf,
  filesOfDiff,
  nodesOfGraph,
  paramsOfWhy,
  analysisArgs,
  onlyOptions,
  countDiagnostics,
  ruleOf,
  NEEDS,
  installCommand,
};
