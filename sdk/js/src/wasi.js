// The entry point inside a WASI 0.2 component built with jco (componentize-js):
//
//   import { runner } from "rosfix-plugin/wasi";
//   import { rule, RULES } from "./rule.js";
//   export const run = runner(rule, RULES);
//
// `run` implements `wasi:cli/run`: it reads all of stdin, runs the rule and writes the
// output to stdout. On failure it prints one line to stderr and the component exits with
// an error, which rosfix reports as W002 with that line.

import { getStderr } from "wasi:cli/stderr@0.2.12";
import { getStdin } from "wasi:cli/stdin@0.2.12";
import { getStdout } from "wasi:cli/stdout@0.2.12";
import { check } from "./index.js";

const CHUNK = 4096;

function readAll() {
  const stdin = getStdin();
  const parts = [];
  let total = 0;
  for (;;) {
    let chunk;
    try {
      chunk = stdin.blockingRead(65536n);
    } catch {
      break; // the stream is closed: end of input
    }
    if (chunk.length === 0) break;
    parts.push(chunk);
    total += chunk.length;
  }
  const bytes = new Uint8Array(total);
  let offset = 0;
  for (const p of parts) {
    bytes.set(p, offset);
    offset += p.length;
  }
  return new TextDecoder().decode(bytes);
}

function write(stream, text) {
  const bytes = new TextEncoder().encode(text);
  for (let i = 0; i < bytes.length; i += CHUNK) {
    stream.blockingWriteAndFlush(bytes.subarray(i, i + CHUNK));
  }
}

/** The `wasi:cli/run` export for a plugin made of `rule` and its declared `rules`. */
export function runner(rule, rules = []) {
  return {
    run() {
      let out;
      try {
        out = check(readAll(), rule, rules);
      } catch (e) {
        write(getStderr(), `${e?.message ?? e}\n`);
        throw e;
      }
      write(getStdout(), out);
    },
  };
}
