# Python runtime component

A generic WASI 0.2 component that runs a plain `.py` rule file, so you do not have to build a
component of your own. rosfix sends the normal plugin input plus one extra field:

```json
"script": { "path": "rules/check.py", "source": "<the file's text>" }
```

The runtime compiles `source` under `path` (so tracebacks name your file and line), executes
it as a fresh module named after the file stem, and calls its `rule(input)`. The script may
also define `RULES`, a list of `rosfix_plugin.RuleInfo`. The rest works as with
`rosfix_plugin.run`: the same input checks, de-duplication, `log` lines and one-line errors
on stderr. The SDK is bundled, so the script can `from rosfix_plugin import Finding, ...`.

The logic is in [`rosfix_plugin/script.py`](../rosfix_plugin/script.py) and is tested
without componentize-py (`tests/test_script.py`); `runner.py` only connects it to the
component's entry point.

## Build

From this directory:

```text
python -m venv .venv
.venv/bin/pip install componentize-py          # Windows: .venv\Scripts\pip
.venv/bin/componentize-py -d wit -w plugin componentize -p . -p .. runner -o rosfix-python-runtime.wasm
```

`-p ..` puts `rosfix_plugin` on the path; `-p .` adds `runner.py`. `wit/` is the same as in
`examples/plugins/python-unnamed-node`: WASI 0.2.12 and a root world `rosfix:plugin/plugin`
that includes `wasi:cli/command`. The component is about 18 MB because it embeds CPython.

## Errors

On failure the runtime prints one line to stderr and exits non-zero (the component reports
failure through `wasi:cli/run`, which the host sees as exit code 1):

```text
input has no "script" field; the Python runtime needs {"path", "source"} of the rule file
rules/check.py:4: SyntaxError: invalid syntax
rules/check.py does not define rule(input)
plugin raised KeyError: 'x' at rules/check.py:12
```
