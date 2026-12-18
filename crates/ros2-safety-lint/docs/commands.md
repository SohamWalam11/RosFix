# Commands

    rosfix [PATH] [OPTIONS]          same as rosfix check
    rosfix <COMMAND> [ARGS]

PATH is a workspace, a src directory or a single package; it defaults to the current
directory. `rosfix <COMMAND> --help` lists every option of a command.

The original single-command form keeps working unchanged: `rosfix src --fix --write`,
`rosfix --print-graph`, `rosfix --list-rules` and the other flags behave as they always
did. A directory that happens to be named like a command is analysed with `rosfix ./check`.

## check

    rosfix check [PATH] [OPTIONS]

Analyses the workspace and prints the findings.

    --format FORMAT            text, json, sarif, rdjson or gitlab (default text)
    -o, --output FILE          write the report to FILE instead of stdout
    --fail-on LEVEL            error, warning, info or never; exit 1 when a finding at
                               or above LEVEL remains (default: fail_on in rosfix.toml,
                               else warning)
    --baseline FILE            hide findings recorded in FILE (see baseline)
    --since REV                report only findings that involve files changed since the
                               git revision REV (committed, staged, unstaged, untracked);
                               the whole workspace is still analysed, and a finding counts
                               when its location or a related location changed
    --distro NAME              humble, jazzy, kilted or rolling (default: ROS_DISTRO)
    --ros-prefix DIR           installed ROS prefix to read, repeatable (default:
                               AMENT_PREFIX_PATH)
    --no-ros                   ignore the installed ROS environment
    --agents a,b               run only these agents (core always runs)
    --config FILE              configuration file (default: PATH/rosfix.toml)
    --assist                   let the fix assistant pick repairs (see assist)
    --online                   attach references from public sources, and build local packs
                               for launched packages no pack covers (see assist)
    --show-queries             with --online, print each query before sending it
    --stats                    per-agent timing and indexing statistics on stderr
    --jobs N                   index on N threads (needs the parallel feature)
    -v, --verbose              also print each finding's rule summary
    --no-color                 plain output (also when NO_COLOR is set)

With the text format the summary goes to stderr; with json or sarif, stdout holds only
the report.

## fix

    rosfix fix [PATH] [OPTIONS]

Computes the automatic fixes, verifies each one by re-analysing the patched workspace in
memory, and prints the verified fixes as a unified diff. Nothing is written.

    --write            write the verified fixes to disk
    --verify-build     also build the workspace before and after the fixes in a
                       temporary copy, and refuse fixes that break a working build
    --assist           include the fix assistant's choices in the diff
    --accept-assist    with --write, also write the assistant's choices
    --trusted          with --write, write only fixes of rules you trust (see below)

`fix` learns from what you keep. Each `fix --write` records which findings it fixed (as a
rule ID and a hash, in the local history), and each later scan of the same workspace records
which of them came back. A rule whose fixes were written at least 3 times and never came back
is trusted; `fix --write --trusted` writes only those and leaves the rest for review. The end
of `fix` lists your record for each rule that has fixes in this run.

All options of check are accepted as well. With `--format json` or `sarif` the diff goes
to stderr. Findings fixed on disk no longer count for the exit code. See
`rosfix docs fixes` for how verification works.

## watch

    rosfix watch [PATH] [--interval-ms N]

Keeps running and re-analyses whenever a file changes, printing findings that appear
(marked +) and disappear (marked -). Only changed files are parsed again and only agents
that read them run again, so a re-analysis usually takes a fraction of a second. Stop it
with Ctrl-C.

## mcp

    rosfix mcp [PATH] [--allow-write] [--distro NAME] [--no-ros]

Runs a Model Context Protocol server over stdio, so an AI assistant (Claude Code, Claude
Desktop, Cursor, VS Code) can use rosfix's analysis. Its tools:

    check            every finding as JSON (optionally of one rule)
    explain          one rule: what it detects and how to fix it
    explain_finding  the findings of one rule (in a file, on a line) with the rule's
                     explanation and their verified fix
    why              where a node's parameters come from and which value wins
    graph            the resolved launch graph (json, text or mermaid)
    topic            one topic: type, publishers, subscribers, findings that name it
    node             one node: executable, topics, parameter sources, findings
    verify_edit      re-analyses with proposed edits in memory: the findings they fix
                     and introduce; writes nothing
    diff             two launch files compared (as `rosfix diff`)
    drift            files compared with a `ros2 param dump` (as `rosfix drift`)
    check_bag        a recording compared with the launch graph (as `rosfix check-bag`)
    triage_log       errors of a runtime log explained (as `rosfix triage`)
    schema           the JSON Schema of each node's parameters (as `rosfix schema`)
    migrate          findings a move to another distribution adds (as `rosfix migrate`)
    doctor           the environment the server runs in (as `rosfix doctor`)
    fix_preview      the verified fixes as a unified diff; writes nothing
    fix_apply        writes verified fixes (see below)

Each tool takes an optional `path`; the default is PATH. Every tool declares an output
schema and returns its result both as structured content and as text. The rule list and
every topic of this manual are readable resources (`rosfix://rules`,
`rosfix://docs/<topic>`). Nothing uses the network.

The server keeps the last analysis of a workspace. The next tool call on the same workspace
and configuration parses again only the files whose content changed, and runs again only
the agents that read those files. Edits made between calls are always seen.

Five prompts give a client ready-made workflows. Each one is a message that tells the model
which tools to call, in what order, and to check every hand-written edit with `verify_edit`
before making it:

    review_workspace [path]               check, explain the errors and warnings, propose fixes
    fix_finding rule [file] [path]        explain one rule's findings and fix them
    trace_parameter node [param] [path]   where a parameter's value comes from, and why
    explain_log log [path]                match a runtime log with the findings that cause it
    plan_migration to [from] [path]       what a move to another distribution breaks

A prompt that is unknown or lacks a required argument is refused with "invalid params".

The server speaks MCP 2024-11-05 to 2025-11-25 (opened with `initialize`) and 2026-07-28
(no handshake: each request names its version, and `server/discover` describes the
server). It keeps no state between requests.

Writing: without `--allow-write` the server never changes a file on its own. With it,
`fix_apply` writes every verified fix. Without it, a 2026-07-28 client that can show forms
(form elicitation) still gets `fix_apply`: the first call returns the verified fixes as a
form for the user, and only the fixes the user selects are verified again and written.
Either way only fixes that pass the same verification as `rosfix fix` are written.

To add it to Claude Code:

    claude mcp add rosfix -- rosfix mcp /path/to/ws

Other clients take the same command in their MCP server settings. Without an install,
`uvx rosfix mcp` runs the PyPI package. The server is listed in the MCP Registry as
`io.github.SohamWalam11/rosfix`.

Typed in a terminal (stdin is a terminal, not a pipe from a client), `rosfix mcp` prints
these setup steps and exits instead of waiting for JSON-RPC.

## lsp

    rosfix lsp [PATH]

Runs a language server on stdin and stdout. It publishes diagnostics for open files,
including unsaved edits, and offers fixes as quick fixes. On a parameter (its name in a
parameter file, a launch file or the code) and on a topic (in a publisher, a subscription
or a remap), it also answers:

    hover        a parameter: its declaration, every value given to it and which one
                 wins (as `rosfix why`); a topic: its publishers and subscribers
    definition   a parameter's declaration in the node's code; a topic's publishers
    references   every value and declaration of the parameter; every publisher,
                 subscription and remap on the topic, across the launch graph

In launch files, the value of each launch argument is shown inline after
`LaunchConfiguration('x')` and `$(var x)` (several values when the file is included with
different arguments). Topics are matched by their resolved name, after namespaces and
remaps. See
`rosfix docs editors`.

## graph

    rosfix graph [PATH] [--format text|json|dot|mermaid|callbacks] [-o FILE]

Prints the resolved launch graph: one section per launch file that can be started on its
own, with every node instance, its package and executable, whether its source code was
found, and how many parameters were bound to it.

    text      one line per node; "+?" after the parameter count means some parameter
              sources could not be read, "(partial)" marks launch files with dynamic parts
    json      nodes and the topics connecting them, for scripts
    dot       Graphviz: dot -Tsvg graph.dot -o graph.svg
    mermaid   a flowchart that renders on GitHub and in most Markdown viewers
    callbacks the static callback graph as JSON (see below)

In dot and mermaid, nodes are boxes and topics are rounded shapes; an arrow goes from each
publisher to the topic and from the topic to each subscriber. Topic names are the final
names after namespaces and remaps. Conditional nodes are drawn dashed (dot) or labelled.

The callbacks format describes what each launched node executes, as read from its source:
the executors its code creates, its callback groups (mutually exclusive or reentrant, and
whether a group is spun by a dedicated executor), and its callbacks. A timer callback has
`period_ms` when the period is written as a literal (`100ms`,
`std::chrono::milliseconds(100)`, `create_timer(0.1, ...)`, `1s / 30`), else null. A
subscription callback has the resolved topic it listens to. `edges` connects each publisher
to the subscription callbacks of the same topic in the same launch graph. The result is a
starting point for response-time analysis or for CARET path definitions; nothing in it is
measured, and callbacks that code creates dynamically are missing.

## rules and explain

    rosfix rules
    rosfix explain P003

`rules` lists every rule with its agent, default severity and name. `explain` prints the
summary and the full explanation of one rule, followed by research papers on that class of
problem (journal, conference and preprint DOIs). `rosfix docs rules` prints all explanations.

## fix --patch-dir

    rosfix fix [PATH] --patch-dir DIR

Writes the verified fixes as one patch and one commit message per ROS package (`PKG.patch`,
`PKG.msg`) instead of changing the workspace. Each message names the package, lists every
problem with its rule summary, and says how the fix was verified, so it can go straight into
a pull request:

    git apply DIR/PKG.patch && git commit -F DIR/PKG.msg

Paths in the patches are relative to the analysed directory, so apply them at that directory
(the repository root when you analyse a whole repository).

## drift

    rosfix drift [PATH] --params DUMP.yaml [--format text|json] [-o FILE]

Compares the parameter values rosfix works out from the files with the values a running
system reports. Record them with `ros2 param dump /node > dump.yaml` (several dumps can
be concatenated). For each running node:

    value differs   the live value is not the one the files give: something else set it
    not applied     the files set a parameter the running node does not have, so ROS 2
                    dropped the value (misspelled name, wrong node key, not declared)
    not launched    the node runs, but no launch file of the workspace starts it

Values that are not literals in the files (substitutions, computed values) are skipped,
and `2` equals `2.0`. Exits with 1 on a differing or dropped value. For topics, types and
QoS against a recording, use `rosfix check-bag`.

## schema

    rosfix schema [PATH] [--node NAME] [-o DIR]

Writes a JSON Schema for the parameter file of each launched node whose code rosfix
found: the parameters the node declares, with their types, declared ranges and allowed
values, and where each is declared. An editor with a YAML language server then marks a
misspelled name, a wrong type or a value out of range while you type.

Without `-o`, the schemas are printed (one schema with `--node`). With `-o DIR`, each is
written to `DIR/<node>.schema.json`, and the `yaml.schemas` setting for the VS Code YAML
extension is printed, mapping every schema to the parameter files the launch graph loads
for that node. Add it to `.vscode/settings.json`, or point one file at its schema with a
first line `# yaml-language-server: $schema=schemas/amcl.schema.json`.

A schema rejects an unknown name only where P003 would report it: a node that loads
plugins accepts any dotted name, and a node whose parameter list rosfix cannot know
accepts any name.

## why

    rosfix why NODE [PATH] [-p PARAM] [--set PARAM=VALUE]... [--format text|json]

Shows where a launched node's parameters come from. For each launch graph that starts the
node, every parameter is listed with its layers in order: the declaration in the node's
source (or knowledge pack) with its type and default, then every parameter file, inline
launch value and SetParameter that sets it. The value the node actually gets is marked
effective (last setting wins; without one, the default). Values the node does not declare are
marked as ignored, and parameters set in more than one place are noted.

NODE is a fully qualified name (/ns/name) or the node's name. In Git Bash, write
`MSYS_NO_PATHCONV=1 rosfix why /ns/name`, or drop the leading slash, because the shell rewrites
arguments that start with `/` into Windows paths. Exits with 1 when no launched node matches.

What if: `--set PARAM=VALUE` (repeatable) gives the node's parameter a different value in
memory, at the place whose value is effective now, re-analyses the workspace and prints the
new chain and the findings that would appear (+) or disappear (-). Nothing is written. A
parameter that is only declared, never set in a file, is refused. Exits with 1 when a finding
would appear.

    rosfix why talker --set rate=5          # + P004: rate is declared as double ...

## diff

    rosfix diff A B [PATH] [--format text|json]

Compares two launch files of the workspace, for example a simulation and a hardware bringup,
or two robots. A and B are launch file paths, or the end of one (`sim.launch.py`). The output
lists:

- nodes that only one of them starts;
- for nodes both start (matched by fully qualified name), every parameter whose effective
  value differs, including one that only one side sets;
- remappings that differ;
- a different package or executable behind the same node name.

Each value comes with the file and line that sets it. Values both sides agree on are not
shown. If part of either launch graph could not be interpreted, a note says differences may be
missing.

## bisect

    rosfix bisect RULE [PATH] [--file TEXT] [--good REV] [--bad REV] [--format text|json]

Finds the commit that introduced a rule's finding. Walks the first-parent history from
`--good` (default: the start of history) to `--bad` (default: HEAD) in a temporary, detached
git worktree, analysing each step, and binary-searches for the first commit at which RULE
reports something (only findings whose location contains `--file`, when given). Your checkout
is not touched and the worktree is removed afterwards. It prints that commit, the last clean
one, and the findings it introduced. Each step is a full analysis, so about log2(commits)
analyses run.

## confirm

    rosfix confirm [PATH] [--launch FILE] [--image IMG] [--seconds N] [--deps] [--dry-run]

Confirms findings at runtime. Needs Docker. The workspace is mounted read-only into a
`ros:<distro>` container (default `ros:jazzy`), copied, built with colcon and launched for N
seconds (default 15). Without `--launch` the workspace's only top-level launch file (one no
other launch file includes) is used; with several, rosfix lists them and asks for one. Then the running nodes, every node's parameters
(`ros2 param dump`) and the topics are compared with the static findings:

- P003 is confirmed when the running node has no such parameter (the value was ignored),
  and not reproduced when it has;
- errors that name a node are confirmed when that node is not running;
- launched nodes that are not running are listed, with the end of the launch log.

The container has no network (`--network none`) unless `--deps` runs `rosdep install`
first. `--dry-run` prints the docker command and the script instead. Without Docker,
`rosfix doctor` shows how to install or start it. Exits with 1 when a
finding is confirmed, the build fails, or a launched node is not running.

## baseline

    rosfix baseline [PATH] [-o FILE]

Records a fingerprint of every current finding in FILE (default rosfix-baseline.json) and
exits 0. Later runs with `--baseline FILE` report only findings that are not in it. A
fingerprint is the rule, the file and the message, without line numbers, so findings
survive unrelated edits above them. This is the usual way to adopt rosfix on an existing
code base: record once, commit the file, fix the old findings over time.

## init

    rosfix init [PATH] [--distro NAME] [--no-ci] [--pre-commit] [--gitlab] [--force] [--dry-run]

Sets up a repository:

    rosfix.toml                   a starting configuration
    .github/workflows/rosfix.yml  a GitHub Actions job (skip with --no-ci)
    .pre-commit-config.yaml       only with --pre-commit
    .gitlab-ci.yml                a GitLab Code Quality job, only with --gitlab

Files that already exist are kept unless `--force` is given. An existing
.pre-commit-config.yaml or .gitlab-ci.yml is never edited, even with `--force`; the entry to add is printed
instead. `--dry-run` shows what would be written. The distribution recorded in rosfix.toml
comes from `--distro`, else ROS_DISTRO, else it is left commented out. The workflow, hook
and GitLab job are pinned to the release of the rosfix that wrote them.

## doctor

    rosfix doctor [--online] [--format text|json]

Checks this machine, one line per item marked ✓ (ok), • (note), ! (warning) or ✗ (error):

- rosfix: its version, the knowledge packs and the fix model. With `--online` it also asks
  api.github.com for the newest release (one fixed request, nothing about the machine or
  workspace is sent).
- Tools: Docker (needed by `confirm` and `fix --verify-build`), colcon and rosdep, each
  with an install hint for this operating system when it is missing.
- The ROS 2 environment of the current shell: distribution, install prefixes, middleware,
  domain ID, discovery settings and DDS configuration files.

Exits 1 if it finds an error. With the PyPI package installed, the same checks also run inside `ros2 doctor`.
See `rosfix docs doctor`.

## migrate

    rosfix migrate [PATH] --to NAME [--from NAME] [--fix [--write]]

Analyses the workspace against the current distribution and against the target, and
reports only the findings that are new on the target. See `rosfix docs migrate`.

## triage

    rosfix triage LOG [PATH] [--format text|json] [-o FILE]

Reads a launch or node log (`-` for stdin), finds the error lines it recognises, and lists
for each one the workspace findings that explain it. Accepts the analysis options of check.
Always exits 0. See `rosfix docs triage`.

## check-bag

    rosfix check-bag BAG [PATH] [--launch FILE] [--format text|json] [-o FILE]

Compares the launch graph with a recording: a rosbag2 directory or metadata.yaml, or
`ros2 topic list -t` output. Reports type mismatches, QoS differences, recorded topics
without a static publisher and, with --launch, published topics missing from the recording.
Exits 1 on a type mismatch. See `rosfix docs check-bag`.

## status

    rosfix status [PATH] [--format text|json]

Reports, for every agent, whether it ran, what it read and checked, its findings, and the
next actions that would let it check more. See `rosfix docs status`.

## report

    rosfix report [PATH] [-o report.html]

Writes one HTML page with everything about the workspace: counts of findings, packages,
files, launch graphs and nodes; every finding grouped by file, with its help and fix; the
agent table from `status`; and the launch graph as a Mermaid diagram. The page is self
contained except for mermaid.js, loaded from jsDelivr to draw the graph; offline, the
graph is shown as its Mermaid source. Above 150 node instances the graph is left out. The
page follows the system's light or dark setting. Useful as a CI artifact:

    rosfix report . -o rosfix-report.html

## dashboard

    rosfix dashboard [PATH] [-o FILE] [--no-open] [--period 7d|30d|90d|all]
    rosfix dashboard [PATH] --web [--no-open] [--period ...]
    rosfix dashboard [PATH] --tui [--period ...]
    rosfix dashboard --export json|csv [--period ...] [-o FILE]
    rosfix dashboard --template -o FILE

Scans the workspace, writes one HTML page and opens it in the default browser. The page
shows:

- the current scan: counts, findings grouped by file (up to 300, errors first) and the
  agent table;
- findings over time in this workspace, as a chart and a table, and how each rule's count
  changed since the first recorded run;
- the fixes written by `rosfix fix --write`;
- which rosfix commands were run, how often and when last;
- the average, fastest and slowest analysis time of the recorded runs. Runs recorded before
  rosfix measured the time have none, and the page says so rather than showing 0.

`--period` limits the history to the runs of the last 7, 30 or 90 days (default: all). The
current scan is always shown.

**Export.** `--export json` writes your recorded runs of the period as one JSON document,
and `--export csv` writes one row per run (time in UTC, command, workspace, findings per
severity, fixes written, analysis time). Columns a run has no value for stay empty. The
export goes to stdout, or to the file `-o` names. It runs no scan and contains only what is
in your local history.

The page is written to `dashboard.html` in rosfix's cache directory unless `-o` names
another file. `--no-open` writes it without starting a browser. The page makes no network
requests. `--template` writes the page without data and without scanning: that copy reads
its data from the URL fragment instead.

**In the terminal.** `--tui` shows the same data in the terminal instead of a browser, with
the same five tabs (Overview, Findings, Trends, Usage, Agents). Switch tabs with the arrow
keys, Tab or `1`-`5`; scroll with the up and down arrows, `j`/`k`, Page Up and Page Down; show
only errors, warnings or notes with `e`, `w` or `n` (`a` shows all again); quit with `q` or
Esc. It needs an interactive terminal.

**On the web.** `--web` opens the same page from the project website
(`https://sohamwalam11.github.io/RosFix/report/`) instead of a local file. The data
travels in the part of the URL after `#` (`#v1=` followed by the compressed data), which
browsers never send to a server: the website receives only the request for the empty page and
the page decodes your data in the browser. The workspace path is shortened to its folder name
because URLs get copied and shared. The URL does stay in your browser history. With
`--no-open` the URL is printed instead of opened. If the data is too large for a URL, rosfix
says so and writes the local page. `ROSFIX_DASHBOARD_URL` points `--web` at another copy of
the page (for example one you host yourself).

**History.** Every rosfix command appends one line to `history.jsonl` in the cache
directory (`ROSFIX_CACHE_DIR`, else `$XDG_CACHE_HOME/rosfix`, `%LOCALAPPDATA%\rosfix` or
`~/.cache/rosfix`). A line holds the time and the command. For commands that analyse a
workspace it also holds the workspace path, the number of findings per severity and per
rule, and the number of fixes written. No file contents or finding messages are recorded,
and nothing is sent anywhere. Set `ROSFIX_NO_HISTORY=1` to stop
recording; delete the file to clear the history.

## telemetry

    rosfix telemetry [on | off | show]

Opt-in usage counters. **Off by default**: rosfix records and sends nothing unless you run
`rosfix telemetry on`. Without an argument it shows the status.

What is sent, once a day is over:

| field | example |
|---|---|
| `id` | a random install id, made by `on` and deleted by `off` |
| `version`, `os` | `0.3.2`, `linux` |
| per day: `commands` | `{"check": 12, "fix": 1}`: runs of each rosfix command |
| per day: `rules` | `{"P004": 3}`: findings of each built-in rule |
| per day: `distros` | `{"jazzy": 12}`: runs per `ROS_DISTRO`, only for released distributions |
| per day: `fixes` | `{"written": 2, "reverted": 1}`: verified fixes written, and fixes undone later |
| per day: `hours` | `{"09": 3, "14": 1}`: runs per UTC hour of the day |

Nothing else: no paths, file contents, package, node or topic names, plugin rule ids, user
or host names. `rosfix telemetry show` prints exactly what the next request would send.

- **Stays off** in CI (`CI`, `GITHUB_ACTIONS`, `GITLAB_CI` and other CI variables), and when
  `DO_NOT_TRACK` is set or `ROSFIX_TELEMETRY` is `0`, `false`, `off` or `no`, even after `on`.
- **Never slows a run.** At most once a day, the sandboxed `rosfix __fetch` helper sends the
  finished days in the background. Its allowlist accepts this one URL for this one request.
  A day that fails to send is dropped, never counted twice.
- **`off`** deletes the local counters and the install id, and asks the server to delete the
  days stored under that id.
- **The server** (a Cloudflare Worker) stores no IP
  addresses. It keeps, instead, the two-letter country Cloudflare derives from the address
  of the request. It deletes days after 13 months and publishes only totals: active, new
  and returning installs, and the counts of commands, rules, distributions, fix outcomes,
  versions, operating systems and countries. Its page adds the public download counts of
  crates.io, PyPI, Hugging Face and GitHub releases:
  <https://rosfix-telemetry.walamsoham-46c.workers.dev/>.

The state is in `telemetry.json` in the cache directory.

## policy

    rosfix policy [PATH] [--launch FILE] [-o policy.xml]

Writes an SROS2 access-control policy (format 0.2.0) from the launch graph: one enclave and
profile per node, allowing exactly the topics, services and actions its code uses. Profiles
rosfix could not complete are marked with a comment. See `rosfix docs policy`.

## nodl export

    rosfix nodl export [PATH] [-o DIR]

Writes a NoDL (Node Definition Language) document for each workspace executable from what
rosfix read in its source, to stdout or as DIR/<package>/<executable>.nodl.yaml. Whatever is
not known statically is written as a `# ?` comment, not guessed. See `rosfix docs nodl`.

## shell

    rosfix shell [PATH]

An interactive prompt for working on one workspace: type the commands of this page without
the `rosfix` prefix (`status`, `check -v`, `fix --write`, `graph --format mermaid`, ...), and
they run on the current workspace. A typo or a failing command does not end the shell; exit
codes are shown instead. Shell commands: `cd PATH` changes the workspace, `pwd` shows it,
`history` lists the commands typed so far, `help` lists all this, and `exit`, `quit` or
end of input (Ctrl-D, or Ctrl-Z then Enter on Windows) leaves. `watch` runs until Ctrl-C,
which also ends the shell, and `lsp` is for editors, so it is not available here.

On a terminal the prompt has line editing: Up and Down walk the history, which is kept in
~/.rosfix_history between sessions, Ctrl-R searches it, Ctrl-C clears the line, and Tab
completes command names, rule ids after `explain`, topics after `docs`, values after
`--format`, and file paths. When the input is a pipe or a file, lines are read as they are,
so scripts can drive the shell.

The shell is optional. Every command works the same from PowerShell, cmd, bash or zsh.

## docs

    rosfix docs            list the topics
    rosfix docs TOPIC      print one topic
    rosfix docs all        print the whole manual

The manual is compiled into the binary and needs no network.

## model

    rosfix model list
    rosfix model pull TIER [--show-queries]

`model list` shows the assist models (built-in, nano, mini, base, large, xl): their size, whether they are
released and whether they are installed. `model pull` downloads a released tier from the rosfix
model repository through the network helper, checks its size, SHA-256, format and tier against
the release list compiled into rosfix, and installs it. Unreleased tiers are refused. See
`rosfix docs models`.

## Exit codes

    0   no finding at or above the --fail-on level (or the command succeeded)
    1   at least one such finding remains; for doctor, an error was found
    2   usage error, unreadable configuration, or another tool error
