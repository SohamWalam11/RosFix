"""Generic Python runtime for rosfix (a WASI 0.2 component, built with componentize-py).

Runs a plain ``.py`` rule file that rosfix sends in the input's ``script`` field
(``{"path", "source"}``), so a user needs no component of their own. The logic is in
:mod:`rosfix_plugin.script`; this file only connects it to the component's entry point.
The SDK is bundled, so the script can ``from rosfix_plugin import Finding, ...``.
"""

from rosfix_plugin.script import run_script
from wit_world import exports


class Run(exports.Run):
    def run(self) -> None:
        code = run_script()
        if code != 0:
            raise SystemExit(code)
