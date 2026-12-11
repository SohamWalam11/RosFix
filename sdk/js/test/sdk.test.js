import assert from "node:assert/strict";
import { test } from "node:test";

import {
  Finding,
  Fix,
  PluginError,
  atOffset,
  check,
  find,
  isComplete,
  lineText,
  lines,
  log,
  matches,
  nodes,
  param,
  ruleInfo,
  topics,
} from "../src/index.js";
import { EndpointSpec, InputBuilder, NodeSpec, summary } from "../src/testing.js";

const unnamed = (input) =>
  nodes(input)
    .filter((n) => n.name == null)
    .map((n) => Finding.on(n.declared_at, "node-unnamed", "name the node"));

test("findings on graph nodes, de-duplicated", () => {
  const twice = (input) => [...unnamed(input), ...unnamed(input)];
  const found = new InputBuilder()
    .node(new NodeSpec("cam", "driver"))
    .node(new NodeSpec("cam", "viewer").name("viewer"))
    .check(twice);
  assert.deepEqual(summary(found), ["pkg/launch/test.launch.py:1:1 node-unnamed"]);
});

test("locations count columns in characters and handle CRLF", () => {
  const file = { path: "a.py", kind: "python", text: "x = 'é'\r\nTODO 🙂 TODO\n" };
  assert.deepEqual(find(file, "TODO"), [
    { path: "a.py", line: 2, column: 1 },
    { path: "a.py", line: 2, column: 8 },
  ]);
  assert.deepEqual(atOffset(file, 1e9), { path: "a.py", line: 3, column: 1 });
  assert.deepEqual(lines(file), [
    [1, "x = 'é'"],
    [2, "TODO 🙂 TODO"],
  ]);
  assert.equal(lineText(file, 2), "TODO 🙂 TODO");
  assert.equal(lineText(file, 3), undefined);
  const m = matches(file, /T(O)DO/);
  assert.equal(m.length, 2);
  assert.deepEqual(m[1].end, { path: "a.py", line: 2, column: 12 });
  assert.equal(m[0].match[1], "O");
});

test("output carries rules, log lines, fixes and related locations", () => {
  const rule = (input) => {
    log("checked\nall");
    const f = input.files[0];
    const [at] = find(f, "bad");
    const end = { ...at, column: at.column + 3 };
    return [
      Finding.on(at, "no-bad", "bad word")
        .withSeverity("error")
        .help("say good")
        .related("pkg/package.xml", "declared here")
        .fix(new Fix("say good").replace(at, end, "good")),
    ];
  };
  const out = new InputBuilder()
    .file("pkg/a.py", "python", "x = bad\n")
    .output(rule, [ruleInfo("no-bad", "No bad words", { severity: "error" })]);
  assert.deepEqual(out, {
    findings: [
      {
        path: "pkg/a.py",
        line: 1,
        column: 5,
        rule: "no-bad",
        message: "bad word",
        severity: "error",
        help: "say good",
        related: [{ path: "pkg/package.xml", message: "declared here" }],
        fix: {
          description: "say good",
          edits: [{ path: "pkg/a.py", line: 1, column: 5, end_line: 1, end_column: 8, text: "good" }],
        },
      },
    ],
    rules: [{ id: "no-bad", summary: "No bad words", severity: "error" }],
    log: ["checked", "all"],
  });
});

test("graph helpers: params, topics, completeness", () => {
  const input = new InputBuilder()
    .node(
      new NodeSpec("cam", "driver")
        .name("drv")
        .param("rate", 5)
        .param("rate", 10)
        .endpoint(EndpointSpec.publisher("/image").msgType("sensor_msgs/msg/Image")),
    )
    .node(new NodeSpec("cam", "viewer").endpoint(EndpointSpec.subscription("/image")))
    .toObject();
  const [lf] = input.graph.launch_files;
  assert.equal(param(lf.nodes[0], "rate").value, 10);
  const [t] = topics(lf);
  assert.equal(t.name, "/image");
  assert.equal(t.publishers[0].node.fq_name, "/drv");
  assert.equal(t.subscriptions.length, 1);
  assert.equal(isComplete(lf), true);
});

test("failures become one PluginError line", () => {
  assert.throws(() => check("not json", unnamed), PluginError);
  assert.throws(
    () => check('{"protocol":2,"files":[]}', unnamed),
    /rosfix sent protocol 2; this plugin understands protocol 1/,
  );
  const thrower = () => {
    throw new RangeError("too\nfar");
  };
  assert.throws(() => new InputBuilder().check(thrower), /plugin threw RangeError: too far/);
  assert.throws(() => new InputBuilder().check(() => [{}]), /not a Finding/);
  assert.throws(() => new Finding("a", "bad id!", "m"), /invalid rule id/);
  assert.throws(() => Finding.on({ path: "a", line: 0, column: 1 }, "r", "m"), /line must be/);
});
