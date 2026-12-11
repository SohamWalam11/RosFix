// Unit-test rules on the host with `node --test`, without writing input JSON or building
// WebAssembly:
//
//   import { InputBuilder, NodeSpec, summary } from "rosfix-plugin/testing";
//
//   const findings = new InputBuilder()
//     .node(new NodeSpec("cam", "driver"))
//     .node(new NodeSpec("cam", "viewer").name("viewer"))
//     .check(rule);
//   assert.deepEqual(summary(findings), ["pkg/launch/test.launch.py:1:1 node-unnamed"]);
//
// `check` serialises the input to protocol JSON and runs the rule the way the component
// does inside rosfix, so a test also covers parsing.

import { PROTOCOL, check as checkJson, evaluate, parseInput } from "./index.js";

const at = (a) => ({ path: a.path, line: a.line, column: a.column });

/** An endpoint for `NodeSpec.endpoint`; located at `<package>/src/<executable>.cpp:1:1`
 * unless given `at`. */
export class EndpointSpec {
  constructor(kind, name) {
    this._kind = kind;
    this._name = name;
    this._type = null;
    this._qos = { reliability: null, durability: null, depth: null, keep_all: false };
    this._at = null;
  }
  static publisher(name) {
    return new EndpointSpec("publisher", name);
  }
  static subscription(name) {
    return new EndpointSpec("subscription", name);
  }
  static serviceServer(name) {
    return new EndpointSpec("service_server", name);
  }
  static serviceClient(name) {
    return new EndpointSpec("service_client", name);
  }
  static actionServer(name) {
    return new EndpointSpec("action_server", name);
  }
  static actionClient(name) {
    return new EndpointSpec("action_client", name);
  }
  msgType(t) {
    this._type = t;
    return this;
  }
  reliability(r) {
    this._qos.reliability = r;
    return this;
  }
  durability(d) {
    this._qos.durability = d;
    return this;
  }
  depth(n) {
    this._qos.depth = n;
    return this;
  }
  keepAll(on = true) {
    this._qos.keep_all = on;
    return this;
  }
  at(location) {
    this._at = location;
    return this;
  }
  _json(defaultAt) {
    return {
      kind: this._kind,
      name: this._name,
      type: this._type,
      qos: { ...this._qos },
      at: at(this._at ?? defaultAt),
    };
  }
}

/** A node for `InputBuilder.node`. Defaults: kind `node`, namespace `/`, no name,
 * implementation `resolved`, endpoints complete. */
export class NodeSpec {
  constructor(pkg, executable) {
    this._kind = "node";
    this._package = pkg;
    this._executable = executable;
    this._name = null;
    this._namespace = "/";
    this._declaredAt = null;
    this._implementation = "resolved";
    this._complete = true;
    this._params = [];
    this._remaps = [];
    this._endpoints = [];
  }
  kind(k) {
    this._kind = k;
    return this;
  }
  name(n) {
    this._name = n;
    return this;
  }
  namespace(ns) {
    this._namespace = ns;
    return this;
  }
  declaredAt(location) {
    this._declaredAt = location;
    return this;
  }
  implementation(i) {
    this._implementation = i;
    return this;
  }
  endpointsComplete(on) {
    this._complete = on;
    return this;
  }
  /** Binds a parameter (located where the node is declared). */
  param(name, value, raw = null) {
    this._params.push({ name, value, raw });
    return this;
  }
  remap(from, to) {
    this._remaps.push({ from, to });
    return this;
  }
  endpoint(e) {
    this._endpoints.push(e);
    return this;
  }
  _json(defaultAt) {
    const declared = this._declaredAt ?? defaultAt;
    const fq =
      this._name == null
        ? null
        : this._namespace === "/"
          ? `/${this._name}`
          : `${this._namespace}/${this._name}`;
    const source = { path: `${this._package}/src/${this._executable}.cpp`, line: 1, column: 1 };
    return {
      kind: this._kind,
      package: this._package,
      executable: this._executable,
      name: this._name,
      namespace: this._namespace,
      fq_name: fq,
      declared_at: at(declared),
      implementation: this._implementation,
      parameters: this._params.map((p) => ({ ...p, at: at(declared) })),
      remaps: this._remaps.map((r) => ({ ...r })),
      endpoints: this._endpoints.map((e) => e._json(source)),
      endpoints_complete: this._complete,
    };
  }
}

/** Builds plugin input with one launch file. Defaults: plugin `test`, launch file
 * `pkg/launch/test.launch.py`. */
export class InputBuilder {
  constructor() {
    this._plugin = "test";
    this._rosfix = null;
    this._options = {};
    this._files = [];
    this._root = "pkg/launch/test.launch.py";
    this._partial = false;
    this._nodes = [];
    this._extra = {};
  }
  plugin(name) {
    this._plugin = name;
    return this;
  }
  rosfixVersion(v) {
    this._rosfix = v;
    return this;
  }
  /** Sets one entry of the plugin's `options`. */
  option(key, value) {
    this._options[key] = value;
    return this;
  }
  file(path, kind, text) {
    this._files.push({ path, kind, text });
    return this;
  }
  launchRoot(path) {
    this._root = path;
    return this;
  }
  partial(on = true) {
    this._partial = on;
    return this;
  }
  /** Adds a node. Without `declaredAt`, the n-th node is declared at line n, column 1,
   * of the launch file. */
  node(n) {
    this._nodes.push(n);
    return this;
  }
  /** Sets any top-level input field, such as `params` or `manifests`. */
  extra(key, value) {
    this._extra[key] = value;
    return this;
  }
  toObject() {
    const launchFiles =
      this._nodes.length || this._partial
        ? [
            {
              root: this._root,
              partial: this._partial,
              nodes: this._nodes.map((n, i) =>
                n._json({ path: this._root, line: i + 1, column: 1 }),
              ),
            },
          ]
        : [];
    const d = { protocol: PROTOCOL, plugin: this._plugin };
    if (this._rosfix != null) d.rosfix = this._rosfix;
    d.options = { ...this._options };
    d.files = [...this._files];
    d.graph = { launch_files: launchFiles };
    return Object.assign(d, this._extra);
  }
  /** The input as rosfix would send it, as JSON text. */
  json() {
    return JSON.stringify(this.toObject());
  }
  /** Runs `rule` through the same path as inside rosfix (parse, check, de-duplicate). */
  check(rule) {
    return evaluate(parseInput(this.json()), rule);
  }
  /** The decoded output the component would write. */
  output(rule, rules = []) {
    return JSON.parse(checkJson(this.json(), rule, rules));
  }
}

/** One line per finding, `path:line:column rule`, for compact assertions. */
export function summary(findings) {
  return [...findings].map((f) => {
    if (f.line !== undefined && f.column !== undefined) return `${f.path}:${f.line}:${f.column} ${f.rule}`;
    if (f.line !== undefined) return `${f.path}:${f.line} ${f.rule}`;
    return `${f.path} ${f.rule}`;
  });
}
