# Changelog

## 0.3.1 (planned)

- A language server for each workspace folder with a package.xml (multi-root workspaces).
- Finds rosfix and its version at start; offers to install it with pip or cargo, and to
  update it when a command needs a newer rosfix.
- Status bar with rosfix's errors and warnings; click it for every command.
- Commands: fix all with a diff preview, where a parameter comes from, explain a rule,
  launch graph, HTML report, dashboard, agent status, migrate, triage a log, doctor, init.
- "Explain rosfix rule …" on the light bulb of every finding.
- `rosfix: check` task and the `$rosfix` problem matcher.
- Settings `rosfix.distro` and `rosfix.statusBar`; `rosfix.extraArgs` now also applies to
  the commands.
- Unit and integration tests; an icon.

## 0.2.10 and earlier

- Starts `rosfix lsp`: findings, quick fixes, hover and plugin code lenses.
