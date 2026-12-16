// The integration tests, run inside VS Code by test/integration/run.js.
'use strict';
const assert = require('assert');
const fs = require('fs');
const path = require('path');
const vscode = require('vscode');

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function until(what, f, ms = 60000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await sleep(250);
  }
}

const tests = [];
const test = (name, f) => tests.push({ name, f });
let api;
const ws = () => vscode.workspace.workspaceFolders[0].uri.fsPath;

test('the extension finds rosfix and starts one language server', async () => {
  const ext = vscode.extensions.getExtension('rosfix.rosfix');
  api = await ext.activate();
  const b = api.binary();
  assert.ok(!b.error, `rosfix not found: ${b.error && b.error.message}`);
  assert.match(b.version, /^\d+\.\d+\.\d+/);
  assert.ok(b.commands.has('lsp') && b.commands.has('why'), [...b.commands].join(','));
  await until('a language server', () => api.clients().length === 1);
});

test('findings arrive as diagnostics with the rule as code', async () => {
  const uri = vscode.Uri.file(path.join(ws(), 'demo/config/talker.yaml'));
  await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(uri));
  const d = await until('a P004 diagnostic', () =>
    vscode.languages.getDiagnostics(uri).find((x) => x.source === 'rosfix' && String(x.code && x.code.value || x.code) === 'P004')
  );
  assert.equal(d.range.start.line, 2);
  assert.equal(d.severity, vscode.DiagnosticSeverity.Error);
});

test('the light bulb has the verified fix and an Explain action', async () => {
  const uri = vscode.Uri.file(path.join(ws(), 'demo/config/talker.yaml'));
  const range = new vscode.Range(2, 10, 2, 11);
  const actions = await until('code actions', async () => {
    const a = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', uri, range);
    return a && a.length >= 2 ? a : null;
  });
  const titles = actions.map((a) => a.title);
  assert.ok(titles.includes('Explain rosfix rule P004'), titles.join(' | '));
  assert.ok(titles.some((t) => /2\.0/.test(t)), titles.join(' | '));
});

test('hover explains the finding', async () => {
  const uri = vscode.Uri.file(path.join(ws(), 'demo/config/talker.yaml'));
  const hovers = await vscode.commands.executeCommand('vscode.executeHoverProvider', uri, new vscode.Position(2, 10));
  const text = hovers.flatMap((h) => h.contents.map((c) => c.value || String(c))).join('\n');
  assert.match(text, /P004/);
});

test('Explain a rule opens the explanation', async () => {
  await vscode.commands.executeCommand('rosfix.explainRule', 'P004');
  const text = await until('the explanation', () => api.result('rules/P004.md'));
  assert.match(text, /params-type-mismatch/);
  assert.equal(vscode.window.activeTextEditor.document.languageId, 'markdown');
});

test('the rosfix task is offered for the workspace', async () => {
  const tasks = await vscode.tasks.fetchTasks({ type: 'rosfix' });
  assert.equal(tasks.length, 1);
  assert.equal(tasks[0].name, 'check');
  assert.deepEqual(tasks[0].problemMatchers, ['$rosfix']);
});

test('the status bar counts the finding', async () => {
  // The status item is not readable through the API; its source, the diagnostics, is.
  const all = vscode.languages.getDiagnostics().flatMap(([, d]) => d).filter((d) => d.source === 'rosfix');
  assert.ok(all.length >= 1);
});

// The extension host's console does not reach the terminal on every platform, so the
// results also go to the file run.js names in ROSFIX_TEST_LOG and prints afterwards.
function log(line) {
  if (process.env.ROSFIX_TEST_LOG) fs.appendFileSync(process.env.ROSFIX_TEST_LOG, line + '\n');
  else console.log(line);
}

async function run() {
  let failed = 0;
  for (const t of tests) {
    try {
      await t.f();
      log(`  ok   ${t.name}`);
    } catch (e) {
      failed++;
      log(`  FAIL ${t.name}\n       ${e && e.stack ? e.stack.split('\n').slice(0, 3).join('\n       ') : e}`);
    }
  }
  log(`${tests.length - failed} passed, ${failed} failed`);
  if (failed) throw new Error(`${failed} integration test(s) failed`);
}

module.exports = { run };
