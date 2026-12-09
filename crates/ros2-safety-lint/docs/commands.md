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

    --format FORMAT            text, json, sarif or rdjson (default text)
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

All options of check are accepted as well. With `--format json` or `sarif` the diff goes
to stderr. Findings fixed on disk no longer count for the exit code. See
`rosfix docs fixes` for how verification works.

## watch

    rosfix watch [PATH] [--interval-ms N]

Keeps running and re-analyses whenever a file changes, printing findings that appear
(marked +) and disappear (marked -). Only changed files are parsed again and only agents
that read them run again, so a re-analysis usually takes a fraction of a second. Stop it
with Ctrl-C.

## lsp

    rosfix lsp [PATH]

Runs a language server on stdin and stdout. It publishes diagnostics for open files,
including unsaved edits. See `rosfix docs editors`.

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

## why

    rosfix why NODE [PATH] [-p PARAM] [--format text|json]

Shows where a launched node's parameters come from. For each launch graph that starts the
node, every parameter is listed with its layers in order: the declaration in the node's
source (or knowledge pack) with its type and default, then every parameter file, inline
launch value and SetParameter that sets it. The value the node actually gets is marked
effective (last setting wins; without one, the default). Values the node does not declare are
marked as ignored, and parameters set in more than one place are noted.

NODE is a fully qualified name (/ns/name) or the node's name. In Git Bash, write
`MSYS_NO_PATHCONV=1 rosfix why /ns/name`, or drop the leading slash, because the shell rewrites
arguments that start with `/` into Windows paths. Exits with 1 when no launched node matches.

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

## baseline

    rosfix baseline [PATH] [-o FILE]

Records a fingerprint of every current finding in FILE (default rosfix-baseline.json) and
exits 0. Later runs with `--baseline FILE` report only findings that are not in it. A
fingerprint is the rule, the file and the message, without line numbers, so findings
survive unrelated edits above them. This is the usual way to adopt rosfix on an existing
code base: record once, commit the file, fix the old findings over time.

## init

    rosfix init [PATH] [--distro NAME] [--no-ci] [--pre-commit] [--force] [--dry-run]

Sets up a repository:

    rosfix.toml                   a starting configuration
    .github/workflows/rosfix.yml  a GitHub Actions job (skip with --no-ci)
    .pre-commit-config.yaml       only with --pre-commit

Files that already exist are kept unless `--force` is given. An existing
.pre-commit-config.yaml is never edited, even with `--force`; the entry to add is printed
instead. `--dry-run` shows what would be written. The distribution recorded in rosfix.toml
comes from `--distro`, else ROS_DISTRO, else it is left commented out.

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
    rosfix dashboard --export json|csv [--period ...] [-o FILE]
    rosfix dashboard --template -o FILE
    rosfix dashboard admin [--period 7d|30d|90d|all] [--export json|csv] [-o FILE] [--no-open]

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

**Creator console.** `rosfix dashboard admin` shows how often rosfix itself is downloaded,
from the public statistics of each package index:

| channel | source | what it counts |
|---|---|---|
| crates.io | `crates.io/api/v1/crates/rosfix` and `.../downloads` | all-time total, total per version, daily downloads for the last 90 days |
| PyPI | `pypistats.org/api/packages/rosfix/overall` | daily downloads with and without mirrors, for the days pypistats keeps (about 180) |
| Hugging Face | `huggingface.co/api/models` and `/api/datasets` (author SohamW11) | downloads per repository in the last 30 days and all time |
| GitHub (owner only) | `api.github.com/repos/SohamWalam11/RosFix/traffic/clones` and `/views`, per day and per week | clones and views with GitHub's unique cloners and visitors, per day, per week and over the 14 days GitHub keeps |

**Unique people.** The GitHub rows are the console's only unique counts: distinct accounts
or machines that cloned or viewed the repository. GitHub shows them only to people with push
access, so rosfix uses your GitHub login: `GH_TOKEN`, else `GITHUB_TOKEN`, else what `gh auth
login` signed in. The token goes to the sandboxed helper on stdin and is sent only to these
traffic URLs. It is never printed, written to the page or export, or stored. Without a token
the GitHub part is skipped. The console shows unique cloners for the latest day, the latest
complete week (GitHub's weeks start on Monday) and the 14 days, and unique visitors for the
14 days. A monthly figure is not available because GitHub keeps 14 days, and unique counts
cannot be added across days. These are people (and CI jobs) fetching the source, not people
running rosfix: anyone who installs from crates.io or PyPI never appears here.

It prints a summary, writes `admin.html` in the cache directory and opens it (default period:
30 days). `--export json` writes everything it fetched and computed, and `--export csv` writes
the daily counts, one row per day, with GitHub's clones, unique cloners, views and unique
visitors in the last four columns.

What the numbers mean:

- Every figure is a download event. It is not an installation or a person: CI jobs, mirrors
  and upgrades download again, and one download can be installed on many machines. The
  channels overlap, so they are never added up.
- rosfix sends no telemetry, so installations, active use and retention are not measured
  and not shown.
- A value a source does not provide is "not available", never 0. That covers PyPI per
  version, Hugging Face for 7 or 90 days, a period that starts before a source's history,
  and days a source has no record for. The change against the previous period is shown
  only when the source covers both periods.

The statistics are public, so no login is needed. The requests go through the same
sandboxed helper as `--online`, whose allowlist accepts exactly these URLs, and they carry
nothing about your machine or workspace. A source that fails is listed with its error; the
command fails only if none answers. It needs a build with network support (the released
binaries have it).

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

`model list` shows the assist models (built-in, nano, mini, base): their size, whether they are
released and whether they are installed. `model pull` downloads a released tier from the rosfix
model repository through the network helper, checks its size, SHA-256, format and tier against
the release list compiled into rosfix, and installs it. Unreleased tiers are refused. See
`rosfix docs models`.

## Exit codes

    0   no finding at or above the --fail-on level (or the command succeeded)
    1   at least one such finding remains; for doctor, an error was found
    2   usage error, unreadable configuration, or another tool error
