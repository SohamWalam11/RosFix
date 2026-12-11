import type { Rule, RuleInfo } from "./index.js";

/** The `wasi:cli/run` export: `export const run = runner(rule, RULES);` */
export function runner(rule: Rule, rules?: RuleInfo[]): { run(): void };
