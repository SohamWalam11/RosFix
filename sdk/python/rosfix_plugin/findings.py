"""What a plugin returns: findings, optional fixes, rule metadata and log lines."""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Any, Optional, Union

from .kinds import Severity
from .model import At

MAX_RELATED = 10
"""rosfix accepts at most this many related locations per finding."""
MAX_LOG_LINES = 100
"""Log lines beyond this many are dropped."""
MAX_LOG_CHARS = 500
"""Each log line is cut to this many characters."""

_RULE_ID = re.compile(r"[A-Za-z0-9_.\-]{1,64}")
_SEVERITIES = {s.value for s in Severity}


def _check_rule_id(rule: str) -> str:
    if not isinstance(rule, str) or not _RULE_ID.fullmatch(rule):
        raise ValueError(f"invalid rule id {rule!r}: use 1-64 characters of A-Z a-z 0-9 _ - .")
    return rule


def _check_severity(s: Union[Severity, str]) -> str:
    value = s.value if isinstance(s, Severity) else s
    if value not in _SEVERITIES:
        raise ValueError(f"invalid severity {s!r}: use info, warning or error")
    return value


def _check_pos(n: Any, what: str) -> int:
    if isinstance(n, bool) or not isinstance(n, int) or n < 1:
        raise ValueError(f"{what} must be an integer >= 1, got {n!r}")
    return n


# --------------------------------------------------------------------------- fixes


@dataclass(frozen=True)
class TextEdit:
    """Replace the text from (line, column) up to, not including, (end_line, end_column).

    Lines and columns are 1-based, columns in characters.
    """

    path: str
    line: int
    column: int
    end_line: int
    end_column: int
    text: str

    def to_dict(self) -> dict:
        return {
            "path": self.path,
            "line": self.line,
            "column": self.column,
            "end_line": self.end_line,
            "end_column": self.end_column,
            "text": self.text,
        }


class Fix:
    """A suggested fix: a description and one or more text edits.

    ``Fix("rename the node").replace(start, end, "driver")``
    """

    __slots__ = ("description", "edits")

    def __init__(self, description: str) -> None:
        self.description = description
        self.edits: list = []

    def replace(self, start: At, end: At, text: str) -> "Fix":
        """Replace the text from ``start`` up to (not including) ``end`` with ``text``.

        Use ``start == end`` to insert. Both locations must be in the same file.
        """
        if start.path != end.path:
            raise ValueError(f"fix edit spans two files: {start.path} and {end.path}")
        _check_pos(start.line, "edit line")
        _check_pos(start.column, "edit column")
        _check_pos(end.line, "edit end_line")
        _check_pos(end.column, "edit end_column")
        if (end.line, end.column) < (start.line, start.column):
            raise ValueError(f"fix edit ends before it starts: {start} to {end}")
        self.edits.append(TextEdit(start.path, start.line, start.column, end.line, end.column, text))
        return self

    def to_dict(self) -> dict:
        if not self.edits:
            raise ValueError(f"fix {self.description!r} has no edits")
        return {"description": self.description, "edits": [e.to_dict() for e in self.edits]}

    def __eq__(self, other: object) -> bool:
        return isinstance(other, Fix) and (self.description, self.edits) == (other.description, other.edits)

    def __repr__(self) -> str:
        return f"Fix({self.description!r}, edits={self.edits!r})"


# --------------------------------------------------------------------------- findings


class Finding:
    """One finding to report. Build it with chained calls::

        Finding.on(node.declared_at, "node-unnamed", "name the node").help("set name=...")

    ``path`` is an input file, or a file the graph points at. ``rule`` is your rule id
    (1-64 characters of ``A-Z a-z 0-9 _ - .``).
    """

    __slots__ = ("_path", "_line", "_column", "_rule", "_message", "_severity", "_help", "_related", "_fix")

    def __init__(self, path: str, rule: str, message: str) -> None:
        self._path = str(path)
        self._line: Optional[int] = None
        self._column: Optional[int] = None
        self._rule = _check_rule_id(rule)
        self._message = str(message)
        if not self._message:
            raise ValueError("a finding needs a non-empty message")
        self._severity: Optional[str] = None
        self._help: Optional[str] = None
        self._related: list = []
        self._fix: Optional[Fix] = None

    @classmethod
    def on(cls, at: At, rule: str, message: str) -> "Finding":
        """A finding at a location, such as ``node.declared_at`` or a result of ``File.find``."""
        return cls(at.path, rule, message).at(at.line, at.column)

    def at(self, line: int, column: int) -> "Finding":
        """1-based line and column (column in characters)."""
        self._line = _check_pos(line, "line")
        self._column = _check_pos(column, "column")
        return self

    def at_line(self, line: int) -> "Finding":
        """A whole 1-based line."""
        self._line = _check_pos(line, "line")
        self._column = None
        return self

    def severity(self, s: Union[Severity, str]) -> "Finding":
        """Overrides the default severity (warning)."""
        self._severity = _check_severity(s)
        return self

    def help(self, text: str) -> "Finding":
        """Text shown under the finding."""
        self._help = str(text)
        return self

    def related(self, at: Union[At, str], message: str) -> "Finding":
        """Another location that explains the finding (at most 10). ``at`` may be a
        plain path to point at a whole file."""
        if len(self._related) >= MAX_RELATED:
            raise ValueError(f"a finding takes at most {MAX_RELATED} related locations")
        if isinstance(at, At):
            item = {"path": at.path, "line": _check_pos(at.line, "line"),
                    "column": _check_pos(at.column, "column"), "message": str(message)}
        else:
            item = {"path": str(at), "message": str(message)}
        self._related.append(item)
        return self

    def fix(self, fix: Fix) -> "Finding":
        """A suggested fix (replaces any earlier one)."""
        if not isinstance(fix, Fix):
            raise TypeError(f"fix() takes a Fix, got {type(fix).__name__}")
        self._fix = fix
        return self

    # Accessors, named like the Rust SDK's.

    @property
    def path(self) -> str:
        return self._path

    @property
    def line(self) -> Optional[int]:
        return self._line

    @property
    def column(self) -> Optional[int]:
        return self._column

    @property
    def rule(self) -> str:
        return self._rule

    @property
    def message(self) -> str:
        return self._message

    @property
    def severity_override(self) -> Optional[str]:
        return self._severity

    @property
    def help_text(self) -> Optional[str]:
        return self._help

    @property
    def related_locations(self) -> list:
        return list(self._related)

    @property
    def suggested_fix(self) -> Optional[Fix]:
        return self._fix

    def key(self) -> tuple:
        """``(path, line, column, rule)``: findings with equal keys are duplicates."""
        return (self._path, self._line, self._column, self._rule)

    def to_dict(self) -> dict:
        """The finding as protocol JSON (unset optional keys are left out)."""
        d: dict = {"path": self._path}
        if self._line is not None:
            d["line"] = self._line
        if self._column is not None:
            d["column"] = self._column
        d["rule"] = self._rule
        d["message"] = self._message
        if self._severity is not None:
            d["severity"] = self._severity
        if self._help is not None:
            d["help"] = self._help
        if self._related:
            d["related"] = [dict(r) for r in self._related]
        if self._fix is not None:
            d["fix"] = self._fix.to_dict()
        return d

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, Finding):
            return NotImplemented
        return all(getattr(self, s) == getattr(other, s) for s in self.__slots__)

    __hash__ = None  # type: ignore[assignment]

    def __repr__(self) -> str:
        pos = self._path
        if self._line is not None:
            pos += f":{self._line}"
            if self._column is not None:
                pos += f":{self._column}"
        return f"Finding({pos} {self._rule}: {self._message!r})"


@dataclass(frozen=True)
class RuleInfo:
    """Metadata for one rule the plugin reports, shown by rosfix (``rules`` in the output)."""

    id: str
    summary: str
    severity: Optional[str] = None
    url: Optional[str] = None

    def __post_init__(self) -> None:
        _check_rule_id(self.id)
        if self.severity is not None:
            object.__setattr__(self, "severity", _check_severity(self.severity))

    def to_dict(self) -> dict:
        d: dict = {"id": self.id, "summary": self.summary}
        if self.severity is not None:
            d["severity"] = self.severity
        if self.url is not None:
            d["url"] = self.url
        return d


# --------------------------------------------------------------------------- log

_log: list = []


def log(message: Any) -> None:
    """Adds a line to the output ``log``, for diagnosing the plugin.

    A message with line breaks adds one line per line. At most 100 lines are kept, each
    cut to 500 characters.
    """
    for line in str(message).splitlines() or [""]:
        if len(_log) >= MAX_LOG_LINES:
            return
        _log.append(line[:MAX_LOG_CHARS])


def _take_log() -> list:
    lines = list(_log)
    _log.clear()
    return lines
