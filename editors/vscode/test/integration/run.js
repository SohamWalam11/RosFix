// Runs the integration suite in a downloaded VS Code against a copy of test/fixture.
// ROSFIX_BIN names the rosfix executable to test (default: rosfix on PATH).
'use strict';
const fs = require('fs');
const os = require('os');
const path = require('path');
const { runTests } = require('@vscode/test-electron');

async function main() {
  const root = path.resolve(__dirname, '../..');
  const ws = fs.mkdtempSync(path.join(os.tmpdir(), 'rosfix-vscode-'));
  const results = path.join(ws, '.results.txt');
  fs.cpSync(path.join(root, 'test/fixture'), ws, { recursive: true });
  fs.mkdirSync(path.join(ws, '.vscode'));
  fs.writeFileSync(
    path.join(ws, '.vscode/settings.json'),
    JSON.stringify({ 'rosfix.path': process.env.ROSFIX_BIN || 'rosfix', 'rosfix.extraArgs': ['--no-ros'] }, null, 2)
  );
  try {
    await runTests({
      // A running stable VS Code blocks a second stable instance: use VSCODE_TEST_VERSION=insiders
      // when testing on a machine where VS Code is open.
      version: process.env.VSCODE_TEST_VERSION || 'stable',
      // VS Code's own paths are long; under a deep checkout on Windows they pass MAX_PATH and
      // its bundled ripgrep fails to start. VSCODE_TEST_CACHE moves the download elsewhere.
      cachePath: process.env.VSCODE_TEST_CACHE || path.join(root, '.vscode-test'),
      extensionDevelopmentPath: root,
      extensionTestsPath: path.join(__dirname, 'suite.js'),
      launchArgs: [ws, '--disable-extensions', '--disable-workspace-trust'],
      extensionTestsEnv: { ROSFIX_NO_HISTORY: '1', DO_NOT_TRACK: '1', ROSFIX_TEST_LOG: results },
    });
  } catch (e) {
    console.error('integration tests failed:', e.message || e);
    process.exitCode = 1;
  } finally {
    if (fs.existsSync(results)) console.log('\n' + fs.readFileSync(results, 'utf8'));
    else console.log('\nthe suite wrote no results: it did not load, or VS Code exited first');
    fs.rmSync(ws, { recursive: true, force: true });
  }
}
main();
