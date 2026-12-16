# rosfix for VS Code

Shows rosfix findings in the editor while you type, offers its verified fixes as quick
fixes, and runs the rosfix commands from the command palette. Every check runs in the
rosfix executable, so the results are the same as `rosfix check` on the command line. The
extension itself sends nothing anywhere.

## Requirements

rosfix on PATH: `pip install rosfix` or `cargo install rosfix`. If it is missing, the
extension offers to install it in a terminal. To use another executable, set `rosfix.path`.

## In the editor

- **Findings** for launch files, parameter YAML, C++ and Python nodes, package manifests,
  CMakeLists.txt, URDF/xacro, SRDF, ros_gz_bridge and security files, updated on every
  edit, including unsaved changes. Only the edited file is parsed again.
- **Quick fixes** (the light bulb, or Ctrl+.) for findings that have a fix. Fixes that
  `rosfix fix --write` would apply on its own are marked preferred. Every finding also has
  "Explain rosfix rule …".
- **Hover** over a finding for its rule, what it means and its links; for a plugin finding,
  the plugin's own rule.
- In rosfix.toml, each `[[plugins]]` entry shows how many findings the plugin reported, or
  why it failed.
- **Status bar**: errors and warnings found by rosfix. Click it for every rosfix command.

A language server starts for each workspace folder that contains a package.xml, so
multi-root workspaces work.

## Commands

Open the command palette (Ctrl+Shift+P) and type "rosfix", or click the status bar item.

| command | what it does |
|---|---|
| Fix all (preview, then apply) | shows every verified fix as one diff, then writes them after you confirm. Unsaved files are saved first. |
| Where does a parameter come from? | pick a node and a parameter: its declaration, every file or launch value that sets it, and which one wins (`rosfix why`) |
| Explain a rule | any rule, from a searchable list |
| Show the launch graph | as text, Mermaid, Graphviz or JSON |
| Open the HTML report | findings, agent status and the launch graph in the browser |
| Open the dashboard | findings over time from your local history (rosfix 0.3 and later) |
| What each agent did | `rosfix status` |
| Check a move to another ROS distribution | `rosfix migrate --to …` |
| Explain a launch log | pick a log file; also in the Explorer's context menu for `.log` files |
| Check this machine | `rosfix doctor` |
| Write rosfix.toml and a CI workflow | `rosfix init`, after showing what it would write |
| Restart, Show output | after installing a new rosfix, or to see the protocol log |

Results open as read-only documents beside the editor. A command that the installed rosfix
does not have yet says so and offers the update.

## Tasks

"Run Task" lists **rosfix: check** for each workspace folder. Its findings go to the
Problems view through the `$rosfix` problem matcher, which you can also use in your own
tasks:

```json
{
  "label": "rosfix",
  "type": "shell",
  "command": "rosfix check . --fail-on never",
  "problemMatcher": "$rosfix"
}
```

## Settings

| setting | default | |
|---|---|---|
| `rosfix.path` | `rosfix` | the executable |
| `rosfix.distro` | (empty) | ROS distribution to check against; empty uses ROS_DISTRO, else the installed ROS |
| `rosfix.extraArgs` | `[]` | extra options for the language server and the commands, e.g. `["--no-ros"]` |
| `rosfix.statusBar` | `true` | show the counts in the status bar |
| `rosfix.trace.server` | `off` | log the protocol messages: off, messages or verbose |

## Building and testing

    cd editors/vscode
    npm ci
    npm test                                   # unit tests
    ROSFIX_BIN=/path/to/rosfix npm run test:integration
    npx @vscode/vsce package                   # rosfix-<version>.vsix

The integration tests start VS Code on a small workspace and check findings, quick fixes,
hover, Explain and the task. With VS Code already open, set `VSCODE_TEST_VERSION=insiders`.
Install a `.vsix` with "Extensions: Install from VSIX...".
