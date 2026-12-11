"""The input rosfix sends to a plugin, as dataclasses, with text and graph helpers.

String-valued "enum" fields hold the raw string rosfix sent (compare them with the
constants in :mod:`rosfix_plugin.kinds`). Unknown fields are ignored and unknown enum
strings are kept as they are, so a plugin keeps working when rosfix adds data.
"""

from __future__ import annotations

from bisect import bisect_right
from dataclasses import dataclass, field
from typing import Any, Callable, Optional

from .kinds import EndpointKind

PROTOCOL = 1
"""The protocol version this SDK implements."""


class InputError(Exception):
    """The input is not valid rosfix plugin JSON."""


# --------------------------------------------------------------------------- locations


@dataclass(frozen=True)
class At:
    """A location in a workspace file: 1-based line and column, column in characters."""

    path: str
    line: int
    column: int

    def __str__(self) -> str:
        return f"{self.path}:{self.line}:{self.column}"


# --------------------------------------------------------------------------- input types


@dataclass
class File:
    """One workspace file."""

    path: str
    kind: str
    text: str
    _starts: Optional[list] = field(default=None, init=False, repr=False, compare=False)

    def _line_starts(self) -> list:
        if self._starts is None:
            starts = [0]
            i = self.text.find("\n")
            while i != -1:
                starts.append(i + 1)
                i = self.text.find("\n", i + 1)
            self._starts = starts
        return self._starts

    def lines(self) -> list:
        """The lines as ``(number, text)`` pairs, numbered from 1, line endings removed.

        Like Rust's ``str::lines``: a final line ending does not start another line.
        """
        if not self.text:
            return []
        parts = self.text.split("\n")
        if parts[-1] == "":
            parts.pop()
        return [(n, p[:-1] if p.endswith("\r") else p) for n, p in enumerate(parts, 1)]

    def line_text(self, n: int) -> Optional[str]:
        """The text of 1-based line ``n`` without its line ending, or None past the end."""
        starts = self._line_starts()
        if n < 1 or n > len(starts):
            return None
        start = starts[n - 1]
        end = starts[n] - 1 if n < len(starts) else len(self.text)
        if n == len(starts) and start == len(self.text):
            return None  # empty text, or the empty "line" after a final newline
        line = self.text[start:end]
        return line[:-1] if line.endswith("\r") else line

    def at_offset(self, index: int) -> At:
        """The location of character ``index`` (a Python ``str`` index) in the text.

        Indexes are clamped to the text, so ``len(text)`` points just after the last
        character.
        """
        index = max(0, min(index, len(self.text)))
        starts = self._line_starts()
        line = bisect_right(starts, index)
        return At(self.path, line, index - starts[line - 1] + 1)

    def find(self, needle: str) -> list:
        """The location of every non-overlapping occurrence of ``needle``."""
        if not needle:
            return []
        out = []
        i = self.text.find(needle)
        while i != -1:
            out.append(self.at_offset(i))
            i = self.text.find(needle, i + len(needle))
        return out

    def tokens(self, pred: Callable[[str], bool]) -> list:
        """Every maximal run of characters for which ``pred(ch)`` is true, as
        ``(At, text)`` pairs. ``file.tokens(str.isidentifier)`` finds identifier-like words."""
        out = []
        text = self.text
        start = None
        for i, ch in enumerate(text):
            if pred(ch):
                if start is None:
                    start = i
            elif start is not None:
                out.append((self.at_offset(start), text[start:i]))
                start = None
        if start is not None:
            out.append((self.at_offset(start), text[start:]))
        return out


@dataclass
class Param:
    """A parameter value bound to a node or written in a parameter file."""

    name: str
    value: Any
    """The value (any JSON), or None when it is not a literal."""
    raw: Optional[str]
    """The value as written, when it is not a literal."""
    at: At


@dataclass
class Remap:
    """A topic remap, both names resolved."""

    from_: str
    to: str


@dataclass
class Qos:
    """Statically known QoS policies (None = not known)."""

    reliability: Optional[str] = None
    durability: Optional[str] = None
    depth: Optional[int] = None
    keep_all: bool = False


@dataclass
class Endpoint:
    """A topic, service or action endpoint of a node."""

    kind: str
    name: str
    msg_type: Optional[str]
    """Message type (``type`` in the JSON), such as ``sensor_msgs/msg/LaserScan``."""
    qos: Qos
    at: At

    def is_topic(self) -> bool:
        """Publisher or subscription."""
        return self.kind in (EndpointKind.PUBLISHER, EndpointKind.SUBSCRIPTION)

    def is_service(self) -> bool:
        """Service server or client."""
        return self.kind in (EndpointKind.SERVICE_SERVER, EndpointKind.SERVICE_CLIENT)

    def is_action(self) -> bool:
        """Action server or client."""
        return self.kind in (EndpointKind.ACTION_SERVER, EndpointKind.ACTION_CLIENT)


@dataclass
class Node:
    """A node started by a launch file."""

    kind: str
    package: Optional[str]
    executable: Optional[str]
    name: Optional[str]
    namespace: str
    fq_name: Optional[str]
    declared_at: At
    implementation: str
    parameters: list = field(default_factory=list)
    remaps: list = field(default_factory=list)
    endpoints: list = field(default_factory=list)
    endpoints_complete: bool = False

    def param(self, name: str) -> Optional[Param]:
        """The effective value of a parameter (the last source wins)."""
        for p in reversed(self.parameters):
            if p.name == name:
                return p
        return None


@dataclass
class Topic:
    """A topic in one launch file: ``(node, endpoint)`` pairs publishing and subscribing."""

    name: str
    publishers: list = field(default_factory=list)
    subscriptions: list = field(default_factory=list)


@dataclass
class Service:
    """A service in one launch file: ``(node, endpoint)`` servers and clients."""

    name: str
    servers: list = field(default_factory=list)
    clients: list = field(default_factory=list)


@dataclass
class Action:
    """An action in one launch file: ``(node, endpoint)`` servers and clients."""

    name: str
    servers: list = field(default_factory=list)
    clients: list = field(default_factory=list)


@dataclass
class LaunchFile:
    """A launch file and the nodes it starts (including through includes)."""

    root: str
    partial: bool = False
    nodes: list = field(default_factory=list)

    def is_complete(self) -> bool:
        """True when rosfix interpreted the whole launch file and found every node's
        endpoints. When False, "nobody publishes X" may be a gap in the analysis."""
        return not self.partial and all(n.endpoints_complete for n in self.nodes)

    def node(self, fq_name: str) -> Optional[Node]:
        """The node with fully qualified name ``fq_name``, such as ``/robot/driver``."""
        for n in self.nodes:
            if n.fq_name == fq_name:
                return n
        return None

    def endpoints(self) -> list:
        """Every endpoint of every node, as ``(node, endpoint)`` pairs."""
        return [(n, e) for n in self.nodes for e in n.endpoints]

    def _group(self, cls, first: str, second: str) -> list:
        groups: dict = {}
        for n, e in self.endpoints():
            if e.kind not in (first, second):
                continue
            g = groups.get(e.name)
            if g is None:
                g = groups[e.name] = cls(e.name)
            side = _SIDES[cls][0 if e.kind == first else 1]
            getattr(g, side).append((n, e))
        return [groups[k] for k in sorted(groups)]

    def topics(self) -> list:
        """The topics of this launch file, sorted by name."""
        return self._group(Topic, EndpointKind.PUBLISHER, EndpointKind.SUBSCRIPTION)

    def topic(self, name: str) -> Optional[Topic]:
        """One topic by resolved name."""
        return next((t for t in self.topics() if t.name == name), None)

    def services(self) -> list:
        """The services of this launch file, sorted by name."""
        return self._group(Service, EndpointKind.SERVICE_SERVER, EndpointKind.SERVICE_CLIENT)

    def service(self, name: str) -> Optional[Service]:
        """One service by resolved name."""
        return next((s for s in self.services() if s.name == name), None)

    def actions(self) -> list:
        """The actions of this launch file, sorted by name."""
        return self._group(Action, EndpointKind.ACTION_SERVER, EndpointKind.ACTION_CLIENT)

    def action(self, name: str) -> Optional[Action]:
        """One action by resolved name."""
        return next((a for a in self.actions() if a.name == name), None)


_SIDES = {
    Topic: ("publishers", "subscriptions"),
    Service: ("servers", "clients"),
    Action: ("servers", "clients"),
}


@dataclass
class Graph:
    """The launch graph: every launch file analysed as a root and the nodes it starts.

    A file included by two analysed launch files appears under both, so
    :meth:`nodes` can return the same declaration more than once.
    """

    launch_files: list = field(default_factory=list)

    def nodes(self) -> list:
        """Every node of every launch file."""
        return [n for lf in self.launch_files for n in lf.nodes]


@dataclass
class ParamSection:
    """The parameters of one node key in a parameter file."""

    node: str
    """The node key as written, such as ``/robot/driver`` or ``/**``."""
    at: At
    params: list = field(default_factory=list)


@dataclass
class ParamFile:
    """A parameter file, as rosfix parsed it."""

    path: str
    sections: list = field(default_factory=list)


@dataclass
class Dependency:
    """One dependency of a package.xml."""

    name: str
    kind: str
    at: At


@dataclass
class Manifest:
    """A package.xml, as rosfix parsed it."""

    path: str
    name: str
    dir: str
    build_type: str
    depends: list = field(default_factory=list)


@dataclass
class Input:
    """Everything rosfix sends to a plugin."""

    protocol: int
    plugin: str
    files: list = field(default_factory=list)
    graph: Graph = field(default_factory=Graph)
    rosfix: Optional[str] = None
    """rosfix's version, when it sends it."""
    options: dict = field(default_factory=dict)
    """The plugin's ``options`` table from rosfix.toml."""
    params: list = field(default_factory=list)
    """Parsed parameter files (empty unless the plugin asks for them)."""
    manifests: list = field(default_factory=list)
    """Parsed package.xml files (empty unless the plugin asks for them)."""
    raw: dict = field(default_factory=dict, repr=False, compare=False)
    """The input JSON object as received, for fields this SDK does not model yet."""

    def files_of_kind(self, kind: str) -> list:
        """Files of one kind, such as ``FileKind.LAUNCH_PY``."""
        return [f for f in self.files if f.kind == kind]

    def file(self, path: str) -> Optional[File]:
        """The input file with this path."""
        return next((f for f in self.files if f.path == path), None)


# --------------------------------------------------------------------------- parsing

_MISSING = object()


def _get(d: dict, key: str, ctx: str, default: Any = _MISSING) -> Any:
    if key in d:
        return d[key]
    if default is _MISSING:
        raise InputError(f"{ctx}: missing field `{key}`")
    return default


def _obj(v: Any, ctx: str) -> dict:
    if not isinstance(v, dict):
        raise InputError(f"{ctx}: expected an object, got {_jtype(v)}")
    return v


def _list(v: Any, ctx: str) -> list:
    if v is None:
        return []
    if not isinstance(v, list):
        raise InputError(f"{ctx}: expected an array, got {_jtype(v)}")
    return v


def _str(v: Any, ctx: str) -> str:
    if not isinstance(v, str):
        raise InputError(f"{ctx}: expected a string, got {_jtype(v)}")
    return v


def _opt_str(v: Any, ctx: str) -> Optional[str]:
    return None if v is None else _str(v, ctx)


def _int(v: Any, ctx: str) -> int:
    if isinstance(v, bool) or not isinstance(v, int):
        raise InputError(f"{ctx}: expected an integer, got {_jtype(v)}")
    return v


def _bool(v: Any, ctx: str) -> bool:
    if not isinstance(v, bool):
        raise InputError(f"{ctx}: expected true or false, got {_jtype(v)}")
    return v


def _jtype(v: Any) -> str:
    if v is None:
        return "null"
    if isinstance(v, bool):
        return "a boolean"
    if isinstance(v, (int, float)):
        return "a number"
    if isinstance(v, str):
        return "a string"
    if isinstance(v, list):
        return "an array"
    return "an object"


def _items(d: dict, key: str, ctx: str, parse: Callable[[Any, str], Any]) -> list:
    return [parse(v, f"{ctx}.{key}[{i}]") for i, v in enumerate(_list(d.get(key), f"{ctx}.{key}"))]


def _at(v: Any, ctx: str) -> At:
    d = _obj(v, ctx)
    return At(
        _str(_get(d, "path", ctx), f"{ctx}.path"),
        _int(_get(d, "line", ctx), f"{ctx}.line"),
        _int(_get(d, "column", ctx), f"{ctx}.column"),
    )


def _file(v: Any, ctx: str) -> File:
    d = _obj(v, ctx)
    return File(
        _str(_get(d, "path", ctx), f"{ctx}.path"),
        _str(_get(d, "kind", ctx), f"{ctx}.kind"),
        _str(_get(d, "text", ctx), f"{ctx}.text"),
    )


def _param(v: Any, ctx: str) -> Param:
    d = _obj(v, ctx)
    return Param(
        _str(_get(d, "name", ctx), f"{ctx}.name"),
        d.get("value"),
        _opt_str(d.get("raw"), f"{ctx}.raw"),
        _at(_get(d, "at", ctx), f"{ctx}.at"),
    )


def _remap(v: Any, ctx: str) -> Remap:
    d = _obj(v, ctx)
    return Remap(_str(_get(d, "from", ctx), f"{ctx}.from"), _str(_get(d, "to", ctx), f"{ctx}.to"))


def _qos(v: Any, ctx: str) -> Qos:
    if v is None:
        return Qos()
    d = _obj(v, ctx)
    depth = d.get("depth")
    return Qos(
        _opt_str(d.get("reliability"), f"{ctx}.reliability"),
        _opt_str(d.get("durability"), f"{ctx}.durability"),
        None if depth is None else _int(depth, f"{ctx}.depth"),
        _bool(d.get("keep_all", False), f"{ctx}.keep_all"),
    )


def _endpoint(v: Any, ctx: str) -> Endpoint:
    d = _obj(v, ctx)
    return Endpoint(
        _str(_get(d, "kind", ctx), f"{ctx}.kind"),
        _str(_get(d, "name", ctx), f"{ctx}.name"),
        _opt_str(d.get("type"), f"{ctx}.type"),
        _qos(d.get("qos"), f"{ctx}.qos"),
        _at(_get(d, "at", ctx), f"{ctx}.at"),
    )


def _node(v: Any, ctx: str) -> Node:
    d = _obj(v, ctx)
    return Node(
        kind=_str(_get(d, "kind", ctx), f"{ctx}.kind"),
        package=_opt_str(d.get("package"), f"{ctx}.package"),
        executable=_opt_str(d.get("executable"), f"{ctx}.executable"),
        name=_opt_str(d.get("name"), f"{ctx}.name"),
        namespace=_str(d.get("namespace", "/"), f"{ctx}.namespace"),
        fq_name=_opt_str(d.get("fq_name"), f"{ctx}.fq_name"),
        declared_at=_at(_get(d, "declared_at", ctx), f"{ctx}.declared_at"),
        implementation=_str(_get(d, "implementation", ctx), f"{ctx}.implementation"),
        parameters=_items(d, "parameters", ctx, _param),
        remaps=_items(d, "remaps", ctx, _remap),
        endpoints=_items(d, "endpoints", ctx, _endpoint),
        endpoints_complete=_bool(d.get("endpoints_complete", False), f"{ctx}.endpoints_complete"),
    )


def _launch_file(v: Any, ctx: str) -> LaunchFile:
    d = _obj(v, ctx)
    return LaunchFile(
        _str(_get(d, "root", ctx), f"{ctx}.root"),
        _bool(d.get("partial", False), f"{ctx}.partial"),
        _items(d, "nodes", ctx, _node),
    )


def _section(v: Any, ctx: str) -> ParamSection:
    d = _obj(v, ctx)
    return ParamSection(
        _str(_get(d, "node", ctx), f"{ctx}.node"),
        _at(_get(d, "at", ctx), f"{ctx}.at"),
        _items(d, "params", ctx, _param),
    )


def _param_file(v: Any, ctx: str) -> ParamFile:
    d = _obj(v, ctx)
    return ParamFile(_str(_get(d, "path", ctx), f"{ctx}.path"), _items(d, "sections", ctx, _section))


def _dependency(v: Any, ctx: str) -> Dependency:
    d = _obj(v, ctx)
    return Dependency(
        _str(_get(d, "name", ctx), f"{ctx}.name"),
        _str(_get(d, "kind", ctx), f"{ctx}.kind"),
        _at(_get(d, "at", ctx), f"{ctx}.at"),
    )


def _manifest(v: Any, ctx: str) -> Manifest:
    d = _obj(v, ctx)
    return Manifest(
        path=_str(_get(d, "path", ctx), f"{ctx}.path"),
        name=_str(_get(d, "name", ctx), f"{ctx}.name"),
        dir=_str(d.get("dir", ""), f"{ctx}.dir"),
        build_type=_str(d.get("build_type", "unknown"), f"{ctx}.build_type"),
        depends=_items(d, "depends", ctx, _dependency),
    )


def parse_input(data: Any) -> Input:
    """Builds an :class:`Input` from decoded JSON and checks the protocol version.

    Raises :class:`InputError` with a readable message when the data does not fit.
    """
    d = _obj(data, "input")
    protocol = _int(_get(d, "protocol", "input"), "input.protocol")
    if protocol != PROTOCOL:
        raise InputError(
            f"rosfix sent protocol {protocol}, this plugin supports {PROTOCOL}; "
            "rebuild it with a newer rosfix-plugin"
        )
    graph = d.get("graph")
    options = d.get("options")
    return Input(
        protocol=protocol,
        plugin=_str(_get(d, "plugin", "input"), "input.plugin"),
        files=_items(d, "files", "input", _file),
        graph=Graph(_items(_obj(graph, "input.graph"), "launch_files", "input.graph", _launch_file))
        if graph is not None
        else Graph(),
        rosfix=_opt_str(d.get("rosfix"), "input.rosfix"),
        options=dict(_obj(options, "input.options")) if options is not None else {},
        params=_items(d, "params", "input", _param_file),
        manifests=_items(d, "manifests", "input", _manifest),
        raw=d,
    )
