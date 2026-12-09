# Python rule plugin (WASI 0.2 component)

`app.py` reports nodes that a launch file starts without an explicit name. It reads rosfix's
resolved launch graph, so it does no launch-file parsing of its own. It uses the Python SDK
in [`sdk/python`](../../../sdk/python) (`rosfix_plugin`), which reads the input, checks the
protocol version and writes the findings.

## Build

```text
python -m venv .venv
.venv/bin/pip install componentize-py          # Windows: .venv\Scripts\pip
.venv/bin/componentize-py -d wit -w plugin componentize -p . -p ../../../sdk/python app -o unnamed_node.wasm
```

`-p ../../../sdk/python` lets componentize-py find `rosfix_plugin` without installing it
(`-p .` keeps `app.py` itself on the path). The SDK is pure standard library, so
componentize-py can bundle it.

`wit/` contains the WASI 0.2.12 interfaces (copied from `wasmtime-wasi` 51) and a root world,
`rosfix:plugin/plugin`, that includes `wasi:cli/command`.

## Use

```toml
[[plugins]]
path = "tools/unnamed_node.wasm"
kinds = ["manifest"]       # the rule only needs the graph, so send almost no file text
# Components already get 20,000,000,000 fuel and 60,000 ms by default (CPython needs much
# more than a Rust plugin); set `fuel` or `timeout_ms` only to go beyond that.
```

## Measured (Windows 11, Intel Core 5 120U)

- The component is 18.6 MB, because it embeds CPython. rosfix allows plugin modules up to
  64 MiB.
- Release build of rosfix, measured while the CPU was busy with other work, so these are
  upper bounds:

  | Run | Time per `rosfix check` |
  |---|---|
  | No plugins | 0.16–0.20 s |
  | Rust plugin | about 0.5 s |
  | Python plugin, first run | 18.5 s (compiles it and fills Wasmtime's cache) |
  | Python plugin, later runs | 0.7–2.0 s (loaded from the cache) |

  Without the cache, every Python run took 7–10 s. A debug build took about 86 s.
- For rules that run on every save (`rosfix lsp`), a Rust plugin (about 137 KB) is still the
  lighter choice.
