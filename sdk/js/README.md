# rosfix-plugin (JavaScript and TypeScript)

Write [rosfix](https://crates.io/crates/rosfix) rules as WebAssembly plugins in JavaScript
or TypeScript. The plugin is built into a WASI 0.2 component with
[jco](https://github.com/bytecodealliance/jco) (componentize-js) and runs in rosfix's
sandbox like any other plugin. The protocol is described in
[docs/PLUGINS.md](../../docs/PLUGINS.md).

Start from the template:

```text
rosfix plugin new my-rule --lang js          # --template graph | text | params | manifest
cd my-rule && npm install && npm test
rosfix plugin test . tests/fixture           # builds my-rule.wasm, runs it in the sandbox
```

## A rule

```js
import { Finding, nodes, ruleInfo } from "rosfix-plugin";

export const RULES = [ruleInfo("node-unnamed", "Launched nodes have an explicit name")];

export function rule(input) {
  return nodes(input)
    .filter((n) => n.name == null && n.kind !== "container")
    .map((n) => Finding.on(n.declared_at, "node-unnamed", "give the node an explicit name"));
}
```

The component's entry point (`app.js` in the template):

```js
import { runner } from "rosfix-plugin/wasi";
import { RULES, rule } from "./rule.js";

export const run = runner(rule, RULES);
```

The input is plain objects, typed in `src/index.d.ts` (`Input`, `Node`, `File`, …). The
package adds:

- **Locations:** `find(file, text)`, `matches(file, regex)`, `atOffset(file, index)`,
  `lines(file)` and `lineText(file, n)` return 1-based lines and columns counted in
  characters, as rosfix expects.
- **Graph queries:** `nodes(input)`, `param(node, name)`, and per launch file `topics`,
  `services`, `actions` and `isComplete`.
- **Findings:** `Finding.on(at, rule, message)` with `.withSeverity()`, `.help()`,
  `.related()` and `.fix(new Fix(description).replace(start, end, text))`.
- **Rule metadata:** `ruleInfo(id, summary, { severity, url })`.
- **Debugging:** `log(message)` lines are shown by rosfix as W003.
- **Robustness:** duplicate findings are dropped; an exception becomes one line on
  stderr, which rosfix shows in W002.

## Tests

`rosfix-plugin/testing` builds input without writing JSON, and `check` runs the rule
through the same parsing as inside rosfix:

```js
import { InputBuilder, NodeSpec, summary } from "rosfix-plugin/testing";

const findings = new InputBuilder()
  .node(new NodeSpec("demo", "talker"))
  .node(new NodeSpec("demo", "listener").name("listener"))
  .check(rule);
assert.deepEqual(summary(findings), ["pkg/launch/test.launch.py:1:1 node-unnamed"]);
```

## Size and speed

The component embeds a JavaScript engine (StarlingMonkey), so it is about 12 MB. A rule
over a small workspace used about 10 million fuel and 9 MiB of memory, well within the
component defaults. The first run compiles the component (minutes in a debug build of
rosfix, much less in a release build); rosfix caches the compiled code afterwards.
