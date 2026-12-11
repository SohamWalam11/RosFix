"""Example rosfix rule plugin in Python (a WASI 0.2 component, built with componentize-py).

Reports nodes started by a launch file without an explicit name. Two launches of the same
executable then get the same default name and collide; an explicit name also makes
parameter files and remaps match predictably. Uses rosfix's resolved launch graph, so
it needs no launch-file parsing of its own.

Uses the rosfix-plugin Python SDK (sdk/python), which handles the JSON protocol.
"""

from rosfix_plugin import Finding, NodeKind, run
from wit_world import exports


def rule(input):
    return [
        Finding.on(node.declared_at, "node-unnamed",
                   f"node `{node.executable or '?'}` is launched without an explicit name")
        .help("set name='...' so two launches of the same executable cannot collide")
        for node in input.graph.nodes()
        if node.name is None and node.kind != NodeKind.CONTAINER
    ]


class Run(exports.Run):
    def run(self) -> None:
        code = run(rule)
        if code != 0:
            raise SystemExit(code)
