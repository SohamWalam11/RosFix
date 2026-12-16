// node --test test/unit.test.js
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const cli = require('../lib/cli');

test('versions are read and compared', () => {
  assert.equal(cli.parseVersion('rosfix 0.2.9\n'), '0.2.9');
  assert.equal(cli.parseVersion('rosfix.exe 0.3.0-dev'), '0.3.0-dev');
  assert.equal(cli.parseVersion('something else'), null);
  assert.equal(cli.compareVersions('0.2.10', '0.2.9'), 1);
  assert.equal(cli.compareVersions('0.3.0-dev', '0.3.0'), -1);
  assert.equal(cli.compareVersions('1.0.0', '1.0.0'), 0);
});

test('subcommands come from the Commands section of --help only', () => {
  const help = [
    'Usage: rosfix [PATH] [OPTIONS]',
    '',
    'Commands:',
    '  check      Analyse a workspace and report findings (the default command)',
    '  why        Show where a node\'s parameters come from: declaration, every file or launch value',
    '             that sets them, and which one wins',
    '  check-bag  Compare the launch graph with a recording',
    '  help       Print this message',
    '',
    'Options:',
    '  -h, --help',
  ].join('\n');
  assert.deepEqual([...cli.parseCommands(help)], ['check', 'why', 'check-bag', 'help']);
  // 0.2.9 has no dashboard: the extension must not offer it as if it worked.
  assert.equal(cli.parseCommands(help).has('dashboard'), false);
});

test('rules, diffs, graph nodes and parameters are parsed', () => {
  const rules = cli.parseRules('R001  core      info    unparsable-file\nP004  params    error   params-type-mismatch   \nnot a rule');
  assert.deepEqual(rules.map((r) => r.id), ['R001', 'P004']);
  assert.equal(rules[1].severity, 'error');

  const fixOut = 'error[P004]: ...\n  --> demo/config/talker.yaml:3:11\n\n--- a/demo/config/talker.yaml\n+++ b/demo/config/talker.yaml\n@@ -1,3 +1,3 @@\n-    rate: 2\n+    rate: 2.0\n';
  const diff = cli.diffOf(fixOut);
  assert.ok(diff.startsWith('--- a/demo/config/talker.yaml'));
  assert.deepEqual(cli.filesOfDiff(diff), ['demo/config/talker.yaml']);
  assert.equal(cli.diffOf('no fixes'), '');

  const graph = { graphs: [{ nodes: [{ name: '/talker' }, { name: '/b' }] }, { nodes: [{ name: '/talker' }] }] };
  assert.deepEqual(cli.nodesOfGraph(graph), ['/b', '/talker']);
  assert.deepEqual(cli.nodesOfGraph({}), []);
  assert.deepEqual(cli.paramsOfWhy([{ params: [{ name: 'rate' }, { name: 'a' }] }]), ['a', 'rate']);
});

test('settings become command-line options', () => {
  assert.deepEqual(cli.analysisArgs({ extraArgs: ['--no-ros'], distro: 'jazzy' }), ['--no-ros', '--distro', 'jazzy']);
  // An explicit --distro in extraArgs wins over the setting.
  assert.deepEqual(cli.analysisArgs({ extraArgs: ['--distro', 'humble'], distro: 'jazzy' }), ['--distro', 'humble']);
  assert.deepEqual(cli.analysisArgs({}), []);
  assert.deepEqual(
    cli.onlyOptions(['--no-ros', '--config', 'a.toml', '--distro', 'jazzy', '--agents=params'], ['--config', '--agents']),
    ['--config', 'a.toml', '--agents=params']
  );
});

test('diagnostics are counted and their rules read', () => {
  const d = [
    { source: 'rosfix', severity: 0, code: 'P004' },
    { source: 'rosfix', severity: 1, code: { value: 'T001' } },
    { source: 'rosfix', severity: 2, code: 'X' },
    { source: 'eslint', severity: 0, code: 'P004' },
  ];
  assert.deepEqual(cli.countDiagnostics(d), { errors: 1, warnings: 1, notes: 1 });
  assert.deepEqual(d.map(cli.ruleOf), ['P004', 'T001', null, null]);
});

test('every command that runs rosfix names a real subcommand', () => {
  const pkg = require('../package.json');
  const contributed = new Set(pkg.contributes.commands.map((c) => c.command));
  for (const [command, sub] of Object.entries(cli.NEEDS)) {
    assert.ok(contributed.has(command), `${command} is contributed`);
    assert.match(sub, /^[a-z-]+$/);
  }
  assert.equal(cli.installCommand('cargo'), 'cargo install rosfix');
  assert.match(cli.installCommand('pip'), /pip install --upgrade rosfix/);
});

test('the problem matcher reads rosfix check output', () => {
  const pkg = require('../package.json');
  const [first, second] = pkg.contributes.problemMatchers[0].pattern;
  const m1 = new RegExp(first.regexp).exec('error[P004]: `rate` is declared as double by node `/talker` but set to integer here');
  assert.equal(m1[first.severity], 'error');
  assert.equal(m1[first.code], 'P004');
  const m2 = new RegExp(second.regexp).exec('  --> demo/config/talker.yaml:3:11');
  assert.deepEqual([m2[second.file], m2[second.line], m2[second.column]], ['demo/config/talker.yaml', '3', '11']);
});
