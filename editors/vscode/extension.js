// rosfix for VS Code. Starts `rosfix lsp` for each workspace folder with a ROS 2 package and
// shows its findings and quick fixes; the commands run the rosfix command line. All analysis
// happens in the rosfix executable. The extension itself sends nothing anywhere.
'use strict';

const vscode = require('vscode');
const { execFile } = require('child_process');
const os = require('os');
const path = require('path');
const { LanguageClient } = require('vscode-languageclient/node');
const cli = require('./lib/cli');

/** Language clients by workspace folder URI. */
const clients = new Map();
/** What `rosfix --version` and `rosfix --help` said: { version, commands } or { error }. */
let binary;
let output;
let statusItem;
/** Read-only result documents by URI path, served by the `rosfix-result` scheme. */
const results = new Map();
const resultChanged = new vscode.EventEmitter();

// Files rosfix reads. Plain XML and YAML are included because launch, URDF, parameter and
// security files often have generic extensions.
const LANGUAGES = ['python', 'cpp', 'xml', 'yaml'];
const PATTERNS = ['**/*.{launch,urdf,xacro,srdf,rviz}', '**/{CMakeLists.txt,package.xml,setup.py,setup.cfg,rosfix.toml}'];
const EXCLUDE = '**/{build,install,log,node_modules,.git}/**';

function settings(folder) {
  const c = vscode.workspace.getConfiguration('rosfix', folder && folder.uri);
  return {
    path: c.get('path', 'rosfix') || 'rosfix',
    extraArgs: c.get('extraArgs', []),
    distro: c.get('distro', ''),
    statusBar: c.get('statusBar', true),
  };
}

// ------------------------------------------------------------------ running the executable

/** Runs rosfix; resolves to { code, stdout, stderr } (code is null when it was killed). */
function run(args, options = {}) {
  const exe = settings(options.folder).path;
  return new Promise((resolve, reject) => {
    const child = execFile(
      exe,
      args,
      {
        cwd: options.cwd || (options.folder && options.folder.uri.fsPath) || os.homedir(),
        maxBuffer: 64 << 20,
        windowsHide: true,
        env: { ...process.env, ...(options.env || {}) },
      },
      (err, stdout, stderr) => {
        if (err && err.code === 'ENOENT') return reject(err);
        resolve({ code: err ? (typeof err.code === 'number' ? err.code : null) : 0, stdout, stderr });
      }
    );
    if (options.token) options.token.onCancellationRequested(() => child.kill());
  });
}

/** Runs rosfix with a progress notification that can cancel it. */
function runWithProgress(title, args, options = {}) {
  return vscode.window.withProgress(
    { location: vscode.ProgressLocation.Notification, title: `rosfix: ${title}`, cancellable: true },
    async (_progress, token) => {
      output.appendLine(`$ rosfix ${args.join(' ')}`);
      const r = await run(args, { ...options, token });
      if (r.stderr.trim()) output.appendLine(r.stderr.trimEnd());
      return { ...r, cancelled: token.isCancellationRequested };
    }
  );
}

/** Finds rosfix and what it supports. Never throws. */
async function probe() {
  try {
    const v = await run(['--version']);
    const h = await run(['--help']);
    binary = { version: cli.parseVersion(v.stdout), commands: cli.parseCommands(h.stdout) };
  } catch (e) {
    binary = { error: e };
  }
  vscode.commands.executeCommand('setContext', 'rosfix.available', !binary.error);
  return binary;
}

/** Offers to install or update rosfix in a terminal. */
async function offerInstall(message) {
  const pick = await vscode.window.showErrorMessage(message, 'Install with pip', 'Install with cargo', 'Set rosfix.path');
  if (pick === 'Set rosfix.path') {
    vscode.commands.executeCommand('workbench.action.openSettings', 'rosfix.path');
  } else if (pick) {
    const t = vscode.window.createTerminal('rosfix install');
    t.show();
    t.sendText(cli.installCommand(pick.endsWith('cargo') ? 'cargo' : 'pip'));
    vscode.window.showInformationMessage('When the install finishes, run "rosfix: Restart" to use it.');
  }
}

/** True if the installed rosfix has `subcommand`; otherwise says so and offers an update. */
async function supports(subcommand) {
  if (!binary) await probe();
  if (binary.error) {
    offerInstall('rosfix was not found. Install it, or set rosfix.path to the executable.');
    return false;
  }
  if (binary.commands.size && !binary.commands.has(subcommand)) {
    offerInstall(`\`rosfix ${subcommand}\` needs a newer rosfix than ${binary.version || 'the installed one'}.`);
    return false;
  }
  return true;
}

// ------------------------------------------------------------------ language servers

async function hasPackage(folder) {
  const found = await vscode.workspace.findFiles(new vscode.RelativePattern(folder, '**/package.xml'), EXCLUDE, 1);
  return found.length > 0;
}

async function startClient(folder) {
  if (clients.has(folder.uri.toString()) || !(await hasPackage(folder))) return;
  const s = settings(folder);
  const base = folder.uri.fsPath.replace(/\\/g, '/');
  const documentSelector = [
    ...LANGUAGES.map((language) => ({ scheme: 'file', language, pattern: `${base}/**/*` })),
    ...PATTERNS.map((p) => ({ scheme: 'file', pattern: `${base}/${p}` })),
  ];
  const client = new LanguageClient(
    'rosfix',
    folders().length > 1 ? `rosfix (${folder.name})` : 'rosfix',
    { command: s.path, args: ['lsp', folder.uri.fsPath, ...cli.analysisArgs(s)], options: { cwd: folder.uri.fsPath } },
    { documentSelector, workspaceFolder: folder, outputChannel: output }
  );
  clients.set(folder.uri.toString(), client);
  try {
    await client.start();
  } catch (err) {
    clients.delete(folder.uri.toString());
    output.appendLine(`could not start ${s.path} lsp: ${err.message}`);
    if (binary && binary.error) offerInstall('rosfix was not found. Install it, or set rosfix.path to the executable.');
    else vscode.window.showErrorMessage(`rosfix: could not start \`${s.path} lsp\` (${err.message}).`);
  }
  updateStatus();
}

async function stopClient(key) {
  const client = clients.get(key);
  clients.delete(key);
  if (client) await client.stop().catch(() => undefined);
}

async function restart() {
  await Promise.all([...clients.keys()].map(stopClient));
  await probe();
  if (!binary.error) for (const f of folders()) await startClient(f);
  else offerInstall('rosfix was not found. Install it, or set rosfix.path to the executable.');
  updateStatus();
}

function folders() {
  return vscode.workspace.workspaceFolders || [];
}

/** The folder of the active editor, the only folder, or one the user picks. */
async function pickFolder() {
  const all = folders();
  if (!all.length) {
    vscode.window.showWarningMessage('rosfix: open a folder with a ROS 2 workspace first.');
    return undefined;
  }
  const editor = vscode.window.activeTextEditor;
  const current = editor && vscode.workspace.getWorkspaceFolder(editor.document.uri);
  if (current || all.length === 1) return current || all[0];
  return vscode.window.showWorkspaceFolderPick({ placeHolder: 'Workspace to analyse' });
}

// ------------------------------------------------------------------ status bar

function updateStatus() {
  if (!statusItem) return;
  if (!settings().statusBar) return statusItem.hide();
  if (binary && binary.error) {
    statusItem.text = '$(error) rosfix';
    statusItem.tooltip = 'rosfix was not found. Click to install it or set rosfix.path.';
    statusItem.backgroundColor = new vscode.ThemeColor('statusBarItem.errorBackground');
    return statusItem.show();
  }
  const all = vscode.languages.getDiagnostics().flatMap(([, d]) => d);
  const c = cli.countDiagnostics(all);
  statusItem.backgroundColor = undefined;
  statusItem.text = `$(shield) rosfix $(error) ${c.errors} $(warning) ${c.warnings}`;
  const md = new vscode.MarkdownString(
    `**rosfix ${(binary && binary.version) || ''}**\n\n` +
      `${c.errors} errors, ${c.warnings} warnings, ${c.notes} notes in open and analysed files.\n\n` +
      `Language server: ${clients.size ? [...clients.keys()].map((k) => vscode.Uri.parse(k).fsPath).join(', ') : 'not running (no package.xml found)'}\n\n` +
      'Click for rosfix commands.'
  );
  statusItem.tooltip = md;
  statusItem.show();
}

const MENU = [
  ['rosfix.fixAll', '$(wrench) Fix all', 'Preview every verified fix as a diff, then apply'],
  ['rosfix.why', '$(question) Where does a parameter come from?', 'rosfix why'],
  ['rosfix.explainRule', '$(book) Explain a rule', 'rosfix explain'],
  ['rosfix.graph', '$(type-hierarchy) Show the launch graph', 'rosfix graph'],
  ['rosfix.report', '$(file-code) Open the HTML report', 'rosfix report'],
  ['rosfix.dashboard', '$(graph) Open the dashboard', 'rosfix dashboard'],
  ['rosfix.status', '$(pulse) What each agent did', 'rosfix status'],
  ['rosfix.migrate', '$(arrow-up) Check a move to another ROS distribution', 'rosfix migrate'],
  ['rosfix.triage', '$(debug) Explain a launch log', 'rosfix triage'],
  ['rosfix.doctor', '$(heart) Check this machine', 'rosfix doctor'],
  ['rosfix.init', '$(new-file) Write rosfix.toml and a CI workflow', 'rosfix init'],
  ['rosfix.restart', '$(debug-restart) Restart', 'Restart the language servers'],
  ['rosfix.showOutput', '$(output) Show output', 'The rosfix output channel'],
];

async function menu() {
  if (binary && binary.error) {
    return offerInstall('rosfix was not found. Install it, or set rosfix.path to the executable.');
  }
  const pick = await vscode.window.showQuickPick(
    MENU.map(([command, label, detail]) => ({ command, label, detail })),
    { placeHolder: `rosfix ${(binary && binary.version) || ''}` }
  );
  if (pick) vscode.commands.executeCommand(pick.command);
}

// ------------------------------------------------------------------ result documents

/** Opens text as a read-only document titled `name` (a path like `why/talker.txt`). */
async function showResult(name, text, language) {
  const uri = vscode.Uri.from({ scheme: 'rosfix-result', path: `/${name}` });
  results.set(uri.path, text);
  resultChanged.fire(uri);
  let doc = await vscode.workspace.openTextDocument(uri);
  if (language && doc.languageId !== language) doc = await vscode.languages.setTextDocumentLanguage(doc, language);
  await vscode.window.showTextDocument(doc, { preview: false, viewColumn: vscode.ViewColumn.Beside });
  return doc;
}

/** Output of a finished command, or a message why there is none. */
function textOf(r, what) {
  if (r.cancelled) return null;
  const text = r.stdout.trim() ? r.stdout : r.stderr;
  if (!text.trim()) {
    vscode.window.showWarningMessage(`rosfix ${what} printed nothing.`);
    return null;
  }
  return text;
}

// ------------------------------------------------------------------ commands

async function fixAll() {
  if (!(await supports('fix'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const dirty = vscode.workspace.textDocuments.filter((d) => d.isDirty && vscode.workspace.getWorkspaceFolder(d.uri) === folder);
  if (dirty.length) {
    const ok = await vscode.window.showWarningMessage(
      `${dirty.length} unsaved file(s) in ${folder.name}. rosfix fixes the files on disk, so save them first.`,
      { modal: true },
      'Save all and continue'
    );
    if (!ok) return;
    await vscode.workspace.saveAll(false);
  }
  const s = settings(folder);
  const r = await runWithProgress('previewing fixes', ['fix', folder.uri.fsPath, ...cli.analysisArgs(s)], { folder });
  if (r.cancelled) return;
  const diff = cli.diffOf(r.stdout);
  if (!diff) {
    vscode.window.showInformationMessage('rosfix: no verified fixes to apply.');
    return;
  }
  const files = cli.filesOfDiff(diff);
  await showResult(`fix/${folder.name}.diff`, diff, 'diff');
  const apply = await vscode.window.showInformationMessage(
    `rosfix: apply ${files.length === 1 ? 'the fix to 1 file' : `fixes to ${files.length} files`} (${files.join(', ')})?`,
    { modal: true, detail: 'Every fix was verified by analysing the workspace again with it applied.' },
    'Apply'
  );
  if (apply !== 'Apply') return;
  const w = await runWithProgress('applying fixes', ['fix', folder.uri.fsPath, '--write', ...cli.analysisArgs(s)], { folder });
  if (w.cancelled) return;
  output.appendLine(w.stdout.trimEnd());
  vscode.window.showInformationMessage(`rosfix: fixes written to ${files.length} file(s). Undo with your version control.`);
}

async function explainRule(id) {
  if (!(await supports('explain'))) return;
  let rule = typeof id === 'string' ? id : undefined;
  if (!rule) {
    const r = await run(['rules']);
    const items = cli.parseRules(r.stdout).map((x) => ({
      label: x.id,
      description: x.name,
      detail: `${x.severity}, agent ${x.agent}`,
    }));
    const pick = await vscode.window.showQuickPick(items, { placeHolder: 'Rule to explain', matchOnDescription: true });
    if (!pick) return;
    rule = pick.label;
  }
  const r = await run(['explain', rule]);
  const text = textOf(r, 'explain');
  if (text) await showResult(`rules/${rule}.md`, `# ${text.trimEnd()}\n`, 'markdown');
}

async function why() {
  if (!(await supports('why'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const s = settings(folder);
  const g = await runWithProgress('reading the launch graph', ['graph', folder.uri.fsPath, '--format', 'json', ...cli.analysisArgs(s)], { folder });
  if (g.cancelled) return;
  let nodes = [];
  try {
    nodes = cli.nodesOfGraph(JSON.parse(g.stdout));
  } catch {
    nodes = [];
  }
  const node = nodes.length
    ? (await vscode.window.showQuickPick(nodes, { placeHolder: 'Node' }))
    : await vscode.window.showInputBox({ prompt: 'Node (fully qualified name or name)', placeHolder: 'controller_server' });
  if (!node) return;
  const j = await run(['why', node, folder.uri.fsPath, '--format', 'json', ...cli.analysisArgs(s)], { folder });
  let params = [];
  try {
    params = cli.paramsOfWhy(JSON.parse(j.stdout));
  } catch {
    params = [];
  }
  const ALL = '$(list-flat) All parameters';
  const param = params.length ? await vscode.window.showQuickPick([ALL, ...params], { placeHolder: 'Parameter' }) : ALL;
  if (!param) return;
  const args = ['why', node, folder.uri.fsPath, ...(param === ALL ? [] : ['-p', param]), ...cli.analysisArgs(s)];
  const r = await runWithProgress(`why ${node}`, args, { folder });
  const text = textOf(r, 'why');
  if (text) await showResult(`why/${node.replace(/^\//, '').replace(/\//g, '_')}${param === ALL ? '' : '.' + param}.txt`, text, 'plaintext');
}

async function graph() {
  if (!(await supports('graph'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const format = await vscode.window.showQuickPick(
    [
      { label: 'text', detail: 'Nodes and the topics that connect them' },
      { label: 'mermaid', detail: 'A Mermaid flowchart, for Markdown and docs' },
      { label: 'dot', detail: 'Graphviz' },
      { label: 'json', detail: 'Everything, for scripts' },
    ],
    { placeHolder: 'Format' }
  );
  if (!format) return;
  const r = await runWithProgress('launch graph', ['graph', folder.uri.fsPath, '--format', format.label, ...cli.analysisArgs(settings(folder))], { folder });
  const text = textOf(r, 'graph');
  const lang = { text: 'plaintext', mermaid: 'markdown', dot: 'dot', json: 'json' }[format.label];
  const body = format.label === 'mermaid' && text ? '```mermaid\n' + text.trimEnd() + '\n```\n' : text;
  if (text) await showResult(`graph/${folder.name}.${format.label === 'mermaid' ? 'md' : format.label}`, body, lang);
}

async function report() {
  if (!(await supports('report'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const file = path.join(os.tmpdir(), `rosfix-report-${folder.name.replace(/[^\w.-]/g, '_')}.html`);
  const r = await runWithProgress('writing the report', ['report', folder.uri.fsPath, '-o', file, ...cli.analysisArgs(settings(folder))], { folder });
  if (r.cancelled) return;
  if (r.code !== 0 && r.code !== 1) {
    vscode.window.showErrorMessage(`rosfix report failed: ${r.stderr.trim() || 'exit code ' + r.code}`);
    return;
  }
  await vscode.env.openExternal(vscode.Uri.file(file));
}

async function dashboard() {
  if (!(await supports('dashboard'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const r = await runWithProgress('opening the dashboard', ['dashboard', folder.uri.fsPath, ...cli.analysisArgs(settings(folder))], { folder });
  if (!r.cancelled && r.code !== 0) vscode.window.showErrorMessage(`rosfix dashboard failed: ${r.stderr.trim() || 'exit code ' + r.code}`);
}

async function status() {
  if (!(await supports('status'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const r = await runWithProgress('agent status', ['status', folder.uri.fsPath, ...cli.analysisArgs(settings(folder))], { folder });
  const text = textOf(r, 'status');
  if (text) await showResult(`status/${folder.name}.txt`, text, 'plaintext');
}

async function migrate() {
  if (!(await supports('migrate'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const to = await vscode.window.showQuickPick(['humble', 'jazzy', 'kilted', 'rolling'], { placeHolder: 'Move the workspace to' });
  if (!to) return;
  // migrate reads the workspace for another distribution: only --config and --agents apply.
  const extra = cli.onlyOptions(cli.analysisArgs(settings(folder)), ['--config', '--agents']);
  const r = await runWithProgress(`migrating to ${to}`, ['migrate', folder.uri.fsPath, '--to', to, '--no-color', ...extra], { folder });
  const text = textOf(r, 'migrate');
  if (text) await showResult(`migrate/${folder.name}-${to}.txt`, text, 'plaintext');
}

async function triage() {
  if (!(await supports('triage'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const picked = await vscode.window.showOpenDialog({
    canSelectMany: false,
    openLabel: 'Explain this log',
    defaultUri: vscode.Uri.file(path.join(os.homedir(), '.ros', 'log')),
    filters: { Logs: ['log', 'txt'], 'All files': ['*'] },
  });
  if (!picked || !picked.length) return;
  const log = picked[0].fsPath;
  const r = await runWithProgress('explaining the log', ['triage', log, folder.uri.fsPath, ...cli.analysisArgs(settings(folder))], { folder });
  const text = textOf(r, 'triage');
  if (text) await showResult(`triage/${path.basename(log)}.txt`, text, 'plaintext');
}

async function doctor() {
  if (!(await supports('doctor'))) return;
  const r = await runWithProgress('checking this machine', ['doctor']);
  const text = textOf(r, 'doctor');
  if (text) await showResult('doctor.txt', text, 'plaintext');
}

async function init() {
  if (!(await supports('init'))) return;
  const folder = await pickFolder();
  if (!folder) return;
  const dry = await run(['init', folder.uri.fsPath, '--dry-run'], { folder });
  const text = textOf(dry, 'init');
  if (!text) return;
  await showResult(`init/${folder.name}.txt`, text, 'plaintext');
  const ok = await vscode.window.showInformationMessage('rosfix: write these files? Existing files are kept.', { modal: true }, 'Write');
  if (ok !== 'Write') return;
  const r = await run(['init', folder.uri.fsPath], { folder });
  output.appendLine((r.stdout + r.stderr).trimEnd());
  if (r.code === 0) vscode.window.showInformationMessage('rosfix: rosfix.toml written.');
  else vscode.window.showErrorMessage(`rosfix init failed: ${r.stderr.trim() || 'exit code ' + r.code}`);
}

// ------------------------------------------------------------------ quick fixes and tasks

/** Adds "Explain rule X" to the light bulb of every rosfix finding. */
class ExplainActions {
  provideCodeActions(_doc, _range, context) {
    const seen = new Set();
    const actions = [];
    for (const d of context.diagnostics) {
      const rule = cli.ruleOf(d);
      if (!rule || seen.has(rule)) continue;
      seen.add(rule);
      const a = new vscode.CodeAction(`Explain rosfix rule ${rule}`, vscode.CodeActionKind.Empty);
      a.command = { command: 'rosfix.explainRule', title: a.title, arguments: [rule] };
      a.diagnostics = [d];
      actions.push(a);
    }
    return actions;
  }
}

/** `rosfix: check` for each workspace folder, reported through the `$rosfix` problem matcher. */
class Tasks {
  provideTasks() {
    return folders().map((f) => this.make({ type: 'rosfix', command: 'check' }, f));
  }

  resolveTask(task) {
    const f = task.scope && typeof task.scope === 'object' ? task.scope : folders()[0];
    return f ? this.make(task.definition, f) : undefined;
  }

  make(definition, folder) {
    const s = settings(folder);
    const command = definition.command === 'fix' ? ['fix', '--write'] : ['check'];
    const exec = new vscode.ProcessExecution(s.path, [...command, folder.uri.fsPath, '--fail-on', 'never', ...cli.analysisArgs(s)], {
      cwd: folder.uri.fsPath,
    });
    const task = new vscode.Task(definition, folder, definition.command === 'fix' ? 'fix --write' : 'check', 'rosfix', exec, ['$rosfix']);
    task.group = vscode.TaskGroup.Build;
    return task;
  }
}

// ------------------------------------------------------------------ activation

async function activate(context) {
  output = vscode.window.createOutputChannel('rosfix');
  statusItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 50);
  statusItem.name = 'rosfix';
  statusItem.command = 'rosfix.menu';
  context.subscriptions.push(
    output,
    statusItem,
    resultChanged,
    vscode.workspace.registerTextDocumentContentProvider('rosfix-result', {
      onDidChange: resultChanged.event,
      provideTextDocumentContent: (uri) => results.get(uri.path) || '',
    }),
    vscode.commands.registerCommand('rosfix.menu', menu),
    vscode.commands.registerCommand('rosfix.restart', restart),
    vscode.commands.registerCommand('rosfix.showOutput', () => output.show()),
    vscode.commands.registerCommand('rosfix.fixAll', fixAll),
    vscode.commands.registerCommand('rosfix.explainRule', explainRule),
    vscode.commands.registerCommand('rosfix.why', why),
    vscode.commands.registerCommand('rosfix.graph', graph),
    vscode.commands.registerCommand('rosfix.report', report),
    vscode.commands.registerCommand('rosfix.dashboard', dashboard),
    vscode.commands.registerCommand('rosfix.status', status),
    vscode.commands.registerCommand('rosfix.migrate', migrate),
    vscode.commands.registerCommand('rosfix.triage', triage),
    vscode.commands.registerCommand('rosfix.doctor', doctor),
    vscode.commands.registerCommand('rosfix.init', init),
    vscode.languages.registerCodeActionsProvider(
      [...LANGUAGES.map((language) => ({ scheme: 'file', language })), ...PATTERNS.map((pattern) => ({ scheme: 'file', pattern }))],
      new ExplainActions(),
      { providedCodeActionKinds: [vscode.CodeActionKind.Empty] }
    ),
    vscode.tasks.registerTaskProvider('rosfix', new Tasks()),
    vscode.languages.onDidChangeDiagnostics(updateStatus),
    vscode.workspace.onDidChangeWorkspaceFolders(async (e) => {
      for (const f of e.removed) await stopClient(f.uri.toString());
      for (const f of e.added) await startClient(f);
      updateStatus();
    }),
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (['rosfix.path', 'rosfix.extraArgs', 'rosfix.distro'].some((k) => e.affectsConfiguration(k))) restart();
      else if (e.affectsConfiguration('rosfix.statusBar')) updateStatus();
    })
  );
  await probe();
  if (binary.error) {
    updateStatus();
    offerInstall('rosfix was not found. Install it, or set rosfix.path to the executable.');
    return api();
  }
  output.appendLine(`rosfix ${binary.version || '(unknown version)'}: ${[...binary.commands].join(', ')}`);
  for (const f of folders()) await startClient(f);
  updateStatus();
  return api();
}

/** What the integration tests look at. */
function api() {
  return {
    binary: () => binary,
    clients: () => [...clients.keys()],
    result: (name) => results.get(`/${name}`),
  };
}

async function deactivate() {
  await Promise.all([...clients.keys()].map(stopClient));
}

module.exports = { activate, deactivate };
