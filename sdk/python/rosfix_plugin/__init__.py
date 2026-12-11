"""Write rosfix rules as WebAssembly plugins in Python.

A plugin reads one JSON object from stdin and writes one to stdout. This package gives
you typed access to the input (workspace files and the resolved launch graph) and
handles the protocol::

    from rosfix_plugin import Finding, NodeKind, run

    def rule(input):
        return [
            Finding.on(n.declared_at, "node-unnamed", "give every node an explicit name")
            for n in input.graph.nodes()
            if n.name is None and n.kind != NodeKind.CONTAINER
        ]

    raise SystemExit(run(rule))

Pure standard library, so componentize-py can bundle it into a WASI component.
Unknown input fields and enum values are tolerated. Test rules with
:mod:`rosfix_plugin.testing`.
"""

from .findings import (
    MAX_LOG_CHARS,
    MAX_LOG_LINES,
    MAX_RELATED,
    Finding,
    Fix,
    RuleInfo,
    TextEdit,
    log,
)
from .kinds import (
    BuildType,
    DependKind,
    Durability,
    EndpointKind,
    FileKind,
    Implementation,
    NodeKind,
    Reliability,
    Severity,
)
from .model import (
    PROTOCOL,
    Action,
    At,
    Dependency,
    Endpoint,
    File,
    Graph,
    Input,
    InputError,
    LaunchFile,
    Manifest,
    Node,
    Param,
    ParamFile,
    ParamSection,
    Qos,
    Remap,
    Service,
    Topic,
    parse_input,
)
from .runner import PluginError, check, check_data, evaluate, run

__version__ = "0.1.0"

__all__ = [
    "PROTOCOL",
    "MAX_LOG_CHARS",
    "MAX_LOG_LINES",
    "MAX_RELATED",
    "Action",
    "At",
    "BuildType",
    "Dependency",
    "DependKind",
    "Durability",
    "Endpoint",
    "EndpointKind",
    "File",
    "FileKind",
    "Finding",
    "Fix",
    "Graph",
    "Implementation",
    "Input",
    "InputError",
    "LaunchFile",
    "Manifest",
    "Node",
    "NodeKind",
    "Param",
    "ParamFile",
    "ParamSection",
    "PluginError",
    "Qos",
    "Reliability",
    "Remap",
    "RuleInfo",
    "Service",
    "Severity",
    "TextEdit",
    "Topic",
    "check",
    "check_data",
    "evaluate",
    "log",
    "parse_input",
    "run",
]
