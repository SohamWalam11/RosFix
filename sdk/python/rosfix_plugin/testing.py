"""Unit-test rules on the host, without writing input JSON or building Wasm::

    from rosfix_plugin.testing import InputBuilder, NodeSpec, summary

    findings = (
        InputBuilder()
        .node(NodeSpec("cam", "driver"))
        .node(NodeSpec("cam", "viewer").name("viewer"))
        .check(rule)
    )
    assert summary(findings) == ["pkg/launch/test.launch.py:1:1 node-unnamed"]

:meth:`InputBuilder.check` serialises the input to protocol JSON and runs the rule the
way :func:`rosfix_plugin.run` does inside rosfix, so a test also covers parsing.
"""

from __future__ import annotations

import json
from typing import Any, Iterable, Optional

from .findings import Finding, RuleInfo
from .kinds import EndpointKind, Implementation, NodeKind
from .model import PROTOCOL, At, Input, parse_input
from .runner import Rule, check as _check, evaluate

__all__ = ["EndpointSpec", "InputBuilder", "NodeSpec", "summary"]


def _at(at: At) -> dict:
    return {"path": at.path, "line": at.line, "column": at.column}


class EndpointSpec:
    """An endpoint for :meth:`NodeSpec.endpoint`. Without :meth:`at`, it is located at
    ``<package>/src/<executable>.cpp:1:1``."""

    def __init__(self, kind: str, name: str) -> None:
        self._kind = str(kind)
        self._name = name
        self._msg_type: Optional[str] = None
        self._reliability: Optional[str] = None
        self._durability: Optional[str] = None
        self._depth: Optional[int] = None
        self._keep_all = False
        self._at: Optional[At] = None

    @classmethod
    def publisher(cls, name: str) -> "EndpointSpec":
        return cls(EndpointKind.PUBLISHER, name)

    @classmethod
    def subscription(cls, name: str) -> "EndpointSpec":
        return cls(EndpointKind.SUBSCRIPTION, name)

    @classmethod
    def service_server(cls, name: str) -> "EndpointSpec":
        return cls(EndpointKind.SERVICE_SERVER, name)

    @classmethod
    def service_client(cls, name: str) -> "EndpointSpec":
        return cls(EndpointKind.SERVICE_CLIENT, name)

    @classmethod
    def action_server(cls, name: str) -> "EndpointSpec":
        return cls(EndpointKind.ACTION_SERVER, name)

    @classmethod
    def action_client(cls, name: str) -> "EndpointSpec":
        return cls(EndpointKind.ACTION_CLIENT, name)

    def msg_type(self, t: str) -> "EndpointSpec":
        """The message type, such as ``sensor_msgs/msg/LaserScan``."""
        self._msg_type = t
        return self

    def reliability(self, r: str) -> "EndpointSpec":
        self._reliability = str(r)
        return self

    def durability(self, d: str) -> "EndpointSpec":
        self._durability = str(d)
        return self

    def depth(self, depth: int) -> "EndpointSpec":
        self._depth = depth
        return self

    def keep_all(self, on: bool = True) -> "EndpointSpec":
        self._keep_all = on
        return self

    def at(self, at: At) -> "EndpointSpec":
        """Where the endpoint is created in source."""
        self._at = at
        return self

    def _json(self, default_at: At) -> dict:
        return {
            "kind": self._kind,
            "name": self._name,
            "type": self._msg_type,
            "qos": {
                "reliability": self._reliability,
                "durability": self._durability,
                "depth": self._depth,
                "keep_all": self._keep_all,
            },
            "at": _at(self._at or default_at),
        }


class NodeSpec:
    """A node for :meth:`InputBuilder.node`. Defaults: kind ``node``, namespace ``/``,
    no name, implementation ``resolved``, endpoints complete."""

    def __init__(self, package: str, executable: str) -> None:
        self._kind = str(NodeKind.NODE)
        self._package = package
        self._executable = executable
        self._name: Optional[str] = None
        self._namespace = "/"
        self._declared_at: Optional[At] = None
        self._implementation = str(Implementation.RESOLVED)
        self._endpoints_complete = True
        self._params: list = []
        self._remaps: list = []
        self._endpoints: list = []

    def kind(self, kind: str) -> "NodeSpec":
        """How the node is started."""
        self._kind = str(kind)
        return self

    def name(self, name: str) -> "NodeSpec":
        """The node name; sets the fully qualified name too."""
        self._name = name
        return self

    def namespace(self, ns: str) -> "NodeSpec":
        """The namespace, such as ``robot`` or ``/robot``."""
        self._namespace = "/" + ns.strip("/")
        return self

    def declared_at(self, at: At) -> "NodeSpec":
        """Where the node is declared."""
        self._declared_at = at
        return self

    def implementation(self, i: str) -> "NodeSpec":
        """Whether rosfix found the node's source. Anything but ``resolved`` also marks
        the endpoints incomplete, as rosfix does."""
        self._implementation = str(i)
        self._endpoints_complete = self._implementation == Implementation.RESOLVED
        return self

    def endpoints_complete(self, complete: bool) -> "NodeSpec":
        self._endpoints_complete = complete
        return self

    def param(self, name: str, value: Any, raw: Optional[str] = None) -> "NodeSpec":
        """Binds a parameter (located where the node is declared)."""
        self._params.append((name, value, raw))
        return self

    def remap(self, from_: str, to: str) -> "NodeSpec":
        """Adds a resolved remap."""
        self._remaps.append((from_, to))
        return self

    def endpoint(self, e: EndpointSpec) -> "NodeSpec":
        self._endpoints.append(e)
        return self

    def _json(self, default_at: At) -> dict:
        declared = self._declared_at or default_at
        fq_name = None
        if self._name is not None:
            fq_name = f"/{self._name}" if self._namespace == "/" else f"{self._namespace}/{self._name}"
        source = At(f"{self._package}/src/{self._executable}.cpp", 1, 1)
        return {
            "kind": self._kind,
            "package": self._package,
            "executable": self._executable,
            "name": self._name,
            "namespace": self._namespace,
            "fq_name": fq_name,
            "declared_at": _at(declared),
            "implementation": self._implementation,
            "parameters": [
                {"name": n, "value": v, "raw": r, "at": _at(declared)} for n, v, r in self._params
            ],
            "remaps": [{"from": f, "to": t} for f, t in self._remaps],
            "endpoints": [e._json(source) for e in self._endpoints],
            "endpoints_complete": self._endpoints_complete,
        }


class InputBuilder:
    """Builds plugin input with one launch file. Defaults: plugin ``test``, launch file
    ``pkg/launch/test.launch.py``."""

    def __init__(self) -> None:
        self._plugin = "test"
        self._rosfix: Optional[str] = None
        self._options: dict = {}
        self._files: list = []
        self._root = "pkg/launch/test.launch.py"
        self._partial = False
        self._nodes: list = []
        self._extra: dict = {}

    def plugin(self, name: str) -> "InputBuilder":
        """The plugin name rosfix passes (its ``name`` in rosfix.toml)."""
        self._plugin = name
        return self

    def rosfix_version(self, version: str) -> "InputBuilder":
        self._rosfix = version
        return self

    def option(self, key: str, value: Any) -> "InputBuilder":
        """Sets one entry of the plugin's ``options``."""
        self._options[key] = value
        return self

    def file(self, path: str, kind: str, text: str) -> "InputBuilder":
        """Adds a workspace file."""
        self._files.append({"path": path, "kind": str(kind), "text": text})
        return self

    def launch_root(self, path: str) -> "InputBuilder":
        """The launch file path; nodes are declared in it unless given another location."""
        self._root = path
        return self

    def partial(self, on: bool = True) -> "InputBuilder":
        """Marks the launch file as only partly interpreted."""
        self._partial = on
        return self

    def node(self, node: NodeSpec) -> "InputBuilder":
        """Adds a node. Without ``declared_at``, the n-th node is declared on line n,
        column 1, of the launch file."""
        self._nodes.append(node)
        return self

    def extra(self, key: str, value: Any) -> "InputBuilder":
        """Sets any top-level input field as raw JSON, such as ``params`` or
        ``manifests``, or a field a future rosfix may send."""
        self._extra[key] = value
        return self

    def to_dict(self) -> dict:
        launch_files = []
        if self._nodes or self._partial:
            launch_files.append({
                "root": self._root,
                "partial": self._partial,
                "nodes": [n._json(At(self._root, i, 1)) for i, n in enumerate(self._nodes, 1)],
            })
        d: dict = {"protocol": PROTOCOL, "plugin": self._plugin}
        if self._rosfix is not None:
            d["rosfix"] = self._rosfix
        d["options"] = dict(self._options)
        d["files"] = list(self._files)
        d["graph"] = {"launch_files": launch_files}
        d.update(self._extra)
        return d

    def to_json(self) -> str:
        """The input as rosfix would send it."""
        return json.dumps(self.to_dict())

    def build(self) -> Input:
        """The input, parsed from :meth:`to_json`."""
        return parse_input(json.loads(self.to_json()))

    def check(self, rule: Rule) -> list:
        """Runs ``rule`` on the input through the same path as :func:`rosfix_plugin.run`
        (parse, validate, de-duplicate). Raises ``PluginError`` if that fails."""
        return evaluate(self.to_json(), rule)

    def output(self, rule: Rule, rules: Optional[Iterable[RuleInfo]] = None) -> dict:
        """The decoded output JSON :func:`rosfix_plugin.run` would write."""
        return json.loads(_check(self.to_json(), rule, rules))


def summary(findings: Iterable[Finding]) -> list:
    """One line per finding, ``path:line:column rule`` (``path:line rule`` or
    ``path rule`` without a full position), for compact assertions."""
    out = []
    for f in findings:
        if f.line is not None and f.column is not None:
            out.append(f"{f.path}:{f.line}:{f.column} {f.rule}")
        elif f.line is not None:
            out.append(f"{f.path}:{f.line} {f.rule}")
        else:
            out.append(f"{f.path} {f.rule}")
    return out
