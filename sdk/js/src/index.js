// Write rosfix rules as WebAssembly plugins in JavaScript or TypeScript.
//
// A plugin reads one JSON object from stdin and writes one to stdout. The input is used
// as plain objects (see index.d.ts for its shape); this module adds locations, findings,
// fixes, rule metadata and the protocol check:
//
//   import { Finding, nodes } from "rosfix-plugin";
//
//   export function rule(input) {
//     return nodes(input)
//       .filter((n) => n.name == null && n.kind !== "container")
//       .map((n) => Finding.on(n.declared_at, "node-unnamed", "give every node an explicit name"));
//   }
//
// No dependencies and no Node.js APIs, so it bundles into a WASI component. Inside the
// component, `rosfix-plugin/wasi` reads stdin and writes stdout.

export const PROTOCOL = 1;
export const MAX_RELATED = 10;
export const MAX_LOG_LINES = 100;
export const MAX_LOG_CHARS = 500;

const RULE_ID = /^[A-Za-z0-9_.-]{1,64}$/;
const SEVERITIES = ["info", "warning", "error"];

/** The input was rejected or the rule failed; the message is what the plugin prints. */
export class PluginError extends Error {
  constructor(message) {
    super(message);
    this.name = "PluginError";
  }
}

function checkRuleId(rule) {
  if (typeof rule !== "string" || !RULE_ID.test(rule)) {
    throw new Error(
      `invalid rule id ${JSON.stringify(rule)}: use 1-64 characters of A-Z a-z 0-9 _ - .`,
    );
  }
  return rule;
}

function checkSeverity(s) {
  if (!SEVERITIES.includes(s)) {
    throw new Error(`invalid severity ${JSON.stringify(s)}: use info, warning or error`);
  }
  return s;
}

function checkPos(n, what) {
  if (!Number.isInteger(n) || n < 1) {
    throw new Error(`${what} must be an integer >= 1, got ${JSON.stringify(n)}`);
  }
  return n;
}

// ------------------------------------------------------------------------- locations

/** Number of characters (code points) in `s`; rosfix counts columns in characters. */
function chars(s) {
  let n = 0;
  for (const _ of s) n++;
  return n;
}

const STARTS = new WeakMap();

function lineStarts(file) {
  let starts = STARTS.get(file);
  if (!starts) {
    starts = [0];
    for (let i = file.text.indexOf("\n"); i !== -1; i = file.text.indexOf("\n", i + 1)) {
      starts.push(i + 1);
    }
    STARTS.set(file, starts);
  }
  return starts;
}

/**
 * The location of `index` (a JavaScript string index) in `file.text`, with a 1-based line
 * and a 1-based column in characters. Indexes are clamped to the text.
 */
export function atOffset(file, index) {
  index = Math.max(0, Math.min(index, file.text.length));
  const starts = lineStarts(file);
  let lo = 0;
  let hi = starts.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (starts[mid] <= index) lo = mid + 1;
    else hi = mid;
  }
  const line = lo;
  const column = chars(file.text.slice(starts[line - 1], index)) + 1;
  return { path: file.path, line, column };
}

/** The location of every non-overlapping occurrence of `needle` in the file. */
export function find(file, needle) {
  const out = [];
  if (!needle) return out;
  for (let i = file.text.indexOf(needle); i !== -1; i = file.text.indexOf(needle, i + needle.length)) {
    out.push(atOffset(file, i));
  }
  return out;
}

/** Every match of a regular expression (made global if it is not), with its location. */
export function matches(file, regex) {
  const re = regex.global ? regex : new RegExp(regex.source, regex.flags + "g");
  re.lastIndex = 0;
  const out = [];
  for (const m of file.text.matchAll(re)) {
    out.push({ at: atOffset(file, m.index), end: atOffset(file, m.index + m[0].length), match: m });
  }
  return out;
}

/**
 * The lines as `[number, text]` pairs, numbered from 1, line endings removed. A final
 * line ending does not start another line.
 */
export function lines(file) {
  if (!file.text) return [];
  const parts = file.text.split("\n");
  if (parts[parts.length - 1] === "") parts.pop();
  return parts.map((p, i) => [i + 1, p.endsWith("\r") ? p.slice(0, -1) : p]);
}

/** The text of 1-based line `n` without its line ending, or undefined past the end. */
export function lineText(file, n) {
  const starts = lineStarts(file);
  if (n < 1 || n > starts.length) return undefined;
  const start = starts[n - 1];
  if (n === starts.length && start === file.text.length) return undefined;
  const end = n < starts.length ? starts[n] - 1 : file.text.length;
  const line = file.text.slice(start, end);
  return line.endsWith("\r") ? line.slice(0, -1) : line;
}

// ------------------------------------------------------------------------- the graph

/** Every node of every launch file (a node in a shared include can appear twice). */
export function nodes(input) {
  return (input.graph?.launch_files ?? []).flatMap((lf) => lf.nodes ?? []);
}

/** The node's last binding of parameter `name` (later bindings win), or undefined. */
export function param(node, name) {
  const ps = (node.parameters ?? []).filter((p) => p.name === name);
  return ps[ps.length - 1];
}

/**
 * True when rosfix interpreted the whole launch file and found every node's endpoints.
 * When false, "nobody publishes X" may be a gap in the analysis.
 */
export function isComplete(launchFile) {
  return !launchFile.partial && (launchFile.nodes ?? []).every((n) => n.endpoints_complete);
}

function group(launchFile, first, second, sides) {
  const groups = new Map();
  for (const node of launchFile.nodes ?? []) {
    for (const endpoint of node.endpoints ?? []) {
      if (endpoint.kind !== first && endpoint.kind !== second) continue;
      let g = groups.get(endpoint.name);
      if (!g) {
        g = { name: endpoint.name, [sides[0]]: [], [sides[1]]: [] };
        groups.set(endpoint.name, g);
      }
      g[endpoint.kind === first ? sides[0] : sides[1]].push({ node, endpoint });
    }
  }
  return [...groups.keys()].sort().map((k) => groups.get(k));
}

/** The launch file's topics, sorted by resolved name: `{ name, publishers, subscriptions }`. */
export function topics(launchFile) {
  return group(launchFile, "publisher", "subscription", ["publishers", "subscriptions"]);
}

/** The launch file's services, sorted by name: `{ name, servers, clients }`. */
export function services(launchFile) {
  return group(launchFile, "service_server", "service_client", ["servers", "clients"]);
}

/** The launch file's actions, sorted by name: `{ name, servers, clients }`. */
export function actions(launchFile) {
  return group(launchFile, "action_server", "action_client", ["servers", "clients"]);
}

// ------------------------------------------------------------------------- fixes

/** A suggested fix: `new Fix("rename the node").replace(start, end, "driver")`. */
export class Fix {
  constructor(description) {
    this.description = String(description);
    this.edits = [];
  }

  /**
   * Replace the text from `start` up to (not including) `end` with `text`. Use the same
   * location twice to insert. Both locations must be in the same file.
   */
  replace(start, end, text) {
    if (start.path !== end.path) {
      throw new Error(`fix edit spans two files: ${start.path} and ${end.path}`);
    }
    checkPos(start.line, "edit line");
    checkPos(start.column, "edit column");
    checkPos(end.line, "edit end_line");
    checkPos(end.column, "edit end_column");
    if (end.line < start.line || (end.line === start.line && end.column < start.column)) {
      throw new Error("fix edit ends before it starts");
    }
    this.edits.push({
      path: start.path,
      line: start.line,
      column: start.column,
      end_line: end.line,
      end_column: end.column,
      text: String(text),
    });
    return this;
  }

  toJSON() {
    if (this.edits.length === 0) throw new Error(`fix "${this.description}" has no edits`);
    return { description: this.description, edits: this.edits };
  }
}

// ------------------------------------------------------------------------- findings

/**
 * One finding to report, built with chained calls:
 * `Finding.on(node.declared_at, "node-unnamed", "name the node").help("set name=...")`.
 */
export class Finding {
  constructor(path, rule, message) {
    this.path = String(path);
    this.rule = checkRuleId(rule);
    this.message = String(message);
    if (!this.message) throw new Error("a finding needs a non-empty message");
    this.line = undefined;
    this.column = undefined;
    this.severity = undefined;
    this.helpText = undefined;
    this.relatedLocations = [];
    this.suggestedFix = undefined;
  }

  /** A finding at a location such as `node.declared_at` or a result of `find`. */
  static on(at, rule, message) {
    return new Finding(at.path, rule, message).at(at.line, at.column);
  }

  /** 1-based line and column (column in characters). */
  at(line, column) {
    this.line = checkPos(line, "line");
    this.column = checkPos(column, "column");
    return this;
  }

  /** A whole 1-based line. */
  atLine(line) {
    this.line = checkPos(line, "line");
    this.column = undefined;
    return this;
  }

  /** Overrides the default severity: "info", "warning" or "error". */
  withSeverity(s) {
    this.severity = checkSeverity(s);
    return this;
  }

  /** Text shown under the finding. */
  help(text) {
    this.helpText = String(text);
    return this;
  }

  /** Another place that explains the finding (at most 10); `at` may be a plain path. */
  related(at, message) {
    if (this.relatedLocations.length >= MAX_RELATED) {
      throw new Error(`a finding takes at most ${MAX_RELATED} related locations`);
    }
    this.relatedLocations.push(
      typeof at === "string"
        ? { path: at, message: String(message) }
        : {
            path: at.path,
            line: checkPos(at.line, "line"),
            column: checkPos(at.column, "column"),
            message: String(message),
          },
    );
    return this;
  }

  /** A suggested fix (replaces any earlier one). */
  fix(fix) {
    if (!(fix instanceof Fix)) throw new Error("fix() takes a Fix");
    this.suggestedFix = fix;
    return this;
  }

  /** `path:line:column:rule`: findings with equal keys are duplicates. */
  key() {
    return `${this.path}:${this.line ?? ""}:${this.column ?? ""}:${this.rule}`;
  }

  /** The finding as protocol JSON (unset optional keys are left out). */
  toJSON() {
    const d = { path: this.path };
    if (this.line !== undefined) d.line = this.line;
    if (this.column !== undefined) d.column = this.column;
    d.rule = this.rule;
    d.message = this.message;
    if (this.severity !== undefined) d.severity = this.severity;
    if (this.helpText !== undefined) d.help = this.helpText;
    if (this.relatedLocations.length) d.related = this.relatedLocations;
    if (this.suggestedFix !== undefined) d.fix = this.suggestedFix.toJSON();
    return d;
  }
}

/** Metadata for one rule the plugin reports (`rules` in the output). */
export function ruleInfo(id, summary, { severity, url } = {}) {
  const r = { id: checkRuleId(id), summary: String(summary) };
  if (severity !== undefined) r.severity = checkSeverity(severity);
  if (url !== undefined) r.url = String(url);
  return r;
}

// ------------------------------------------------------------------------- log

let LOG = [];

/**
 * Adds a line to the output `log`, shown by rosfix as W003. A message with line breaks
 * adds one line per line; at most 100 lines are kept, each cut to 500 characters.
 */
export function log(message) {
  for (const line of String(message).split(/\r?\n/)) {
    if (LOG.length >= MAX_LOG_LINES) return;
    LOG.push([...line].slice(0, MAX_LOG_CHARS).join(""));
  }
}

// ------------------------------------------------------------------------- the protocol

function describe(e) {
  const name = e?.name ?? typeof e;
  const message = String(e?.message ?? e).split(/\s+/).join(" ").trim();
  return message ? `plugin threw ${name}: ${message}` : `plugin threw ${name}`;
}

/** Decodes and checks the input JSON; throws PluginError when rosfix sent something else. */
export function parseInput(jsonText) {
  let input;
  try {
    input = JSON.parse(jsonText);
  } catch (e) {
    throw new PluginError(`input is not rosfix plugin JSON: ${e.message}`);
  }
  if (input === null || typeof input !== "object" || Array.isArray(input)) {
    throw new PluginError("input is not rosfix plugin JSON: not an object");
  }
  if (input.protocol !== PROTOCOL) {
    throw new PluginError(
      `rosfix sent protocol ${JSON.stringify(input.protocol)}; this plugin understands protocol ${PROTOCOL}`,
    );
  }
  if (!Array.isArray(input.files)) {
    throw new PluginError("input is not rosfix plugin JSON: `files` is not a list");
  }
  input.options ??= {};
  input.graph ??= { launch_files: [] };
  input.graph.launch_files ??= [];
  return input;
}

/**
 * Runs `rule` on decoded input and de-duplicates its findings (same path, line, column
 * and rule: the first is kept). Throws PluginError when the rule throws or returns
 * something other than findings.
 */
export function evaluate(input, rule) {
  let found;
  try {
    const result = rule(input);
    if (result == null) throw new TypeError("the rule returned nothing; return a list of Finding");
    found = [...result];
    for (const f of found) {
      if (!(f instanceof Finding)) throw new TypeError("the rule returned something that is not a Finding");
    }
  } catch (e) {
    if (e instanceof PluginError) throw e;
    throw new PluginError(describe(e));
  }
  const seen = new Set();
  return found.filter((f) => {
    const k = f.key();
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/**
 * Parses `jsonText` as plugin input, applies `rule` and returns the output JSON. `rules`
 * declares the rule ids the plugin reports. Throws PluginError on failure.
 */
export function check(jsonText, rule, rules = []) {
  LOG = [];
  try {
    const found = evaluate(parseInput(jsonText), rule);
    const out = { findings: found.map((f) => f.toJSON()) };
    if (rules.length) out.rules = rules;
    if (LOG.length) out.log = LOG;
    return JSON.stringify(out);
  } catch (e) {
    if (e instanceof PluginError) throw e;
    throw new PluginError(describe(e));
  } finally {
    LOG = [];
  }
}
