"""Reading the input, running the rule and writing the output."""

from __future__ import annotations

import json
import os
import sys
import traceback
from typing import Any, Callable, Iterable, Optional, TextIO

from . import findings as _findings
from .findings import Finding, RuleInfo
from .model import Input, InputError, parse_input

Rule = Callable[[Input], Iterable[Finding]]

_SDK_DIR = os.path.dirname(os.path.abspath(__file__)) + os.sep


class PluginError(Exception):
    """The input was rejected or the rule failed; the message is what ``run`` prints."""


def _describe(exc: BaseException) -> str:
    """``plugin raised ValueError: bad value at app.py:12`` on one line."""
    message = " ".join(str(exc).split())
    text = f"plugin raised {type(exc).__name__}"
    if message:
        text += f": {message}"
    frames = traceback.extract_tb(exc.__traceback__)
    # Point at the plugin's own code, not the SDK frame that raised.
    user = [f for f in frames if not os.path.abspath(f.filename).startswith(_SDK_DIR)]
    frame = (user or frames or [None])[-1]
    if frame is not None:
        # A script run by the Python runtime is compiled under its workspace-relative
        # path, which is kept whole; absolute paths are shortened to the file name.
        name = frame.filename
        if os.path.isabs(name):
            name = os.path.basename(name)
        text += f" at {name}:{frame.lineno}"
    return text


def _dedupe(found: list) -> list:
    seen = set()
    out = []
    for f in found:
        k = f.key()
        if k not in seen:
            seen.add(k)
            out.append(f)
    return out


def parse_json(json_text: str) -> Any:
    """Decodes ``json_text``; raises :class:`PluginError` if it is not JSON."""
    try:
        return json.loads(json_text)
    except ValueError as e:
        raise PluginError(f"input is not rosfix plugin JSON: {e}") from None


def evaluate(json_text: str, rule: Rule) -> list:
    """Parses and version-checks ``json_text``, applies ``rule`` and de-duplicates the
    findings (same path, line, column and rule: the first is kept).

    Raises :class:`PluginError` when the input is rejected or the rule raises.
    """
    return _evaluate_data(parse_json(json_text), rule)


def _evaluate_data(data: Any, rule: Rule) -> list:
    """:func:`evaluate` on input that is already decoded from JSON."""
    try:
        inp = parse_input(data)
    except InputError as e:
        msg = str(e)
        if not msg.startswith("rosfix sent protocol"):
            msg = f"input is not rosfix plugin JSON: {msg}"
        raise PluginError(msg) from None
    try:
        result = rule(inp)
        if result is None:
            raise TypeError("the rule returned None; return a list of Finding")
        found = list(result)
        for f in found:
            if not isinstance(f, Finding):
                raise TypeError(f"the rule returned a {type(f).__name__}, not a Finding")
    except Exception as e:  # noqa: BLE001 - every failure is reported, never a crash
        raise PluginError(_describe(e)) from e
    return _dedupe(found)


def check(json_text: str, rule: Rule, rules: Optional[Iterable[RuleInfo]] = None) -> str:
    """Parses ``json_text`` as plugin input, applies ``rule`` and returns the output JSON.

    :func:`run` uses this. To test a rule, ``testing.InputBuilder.check`` is simpler.
    Raises :class:`PluginError` on failure.
    """
    return check_data(parse_json(json_text), rule, rules)


def check_data(data: Any, rule: Rule, rules: Optional[Iterable[RuleInfo]] = None) -> str:
    """:func:`check` on input that is already decoded from JSON (e.g. a ``dict``).

    For hosts that need to look at or remove fields before the rule runs, such as the
    Python runtime (:mod:`rosfix_plugin.script`). Raises :class:`PluginError` on failure.
    """
    _findings._take_log()
    try:
        found = _evaluate_data(data, rule)
        out: dict[str, Any] = {"findings": [f.to_dict() for f in found]}
        infos = [r.to_dict() for r in (rules or [])]
    except PluginError:
        raise
    except Exception as e:  # noqa: BLE001 - e.g. a Fix without edits
        raise PluginError(_describe(e)) from e
    finally:
        lines = _findings._take_log()
    if infos:
        out["rules"] = infos
    if lines:
        out["log"] = lines
    return json.dumps(out, separators=(",", ":"))


def _read_all(stream: TextIO) -> str:
    buf = getattr(stream, "buffer", None)
    if buf is not None:
        return buf.read().decode("utf-8")
    return stream.read()


def run(
    rule: Rule,
    rules: Optional[Iterable[RuleInfo]] = None,
    *,
    stdin: Optional[TextIO] = None,
    stdout: Optional[TextIO] = None,
    stderr: Optional[TextIO] = None,
) -> int:
    """Reads the input from stdin, runs ``rule`` and writes the findings to stdout.

    Returns the exit code: 0 on success. On any error it prints one line to stderr and
    returns 2, which rosfix reports as W002. ``rules`` adds metadata for the rule ids
    the plugin reports. ``stdin``/``stdout``/``stderr`` default to the ``sys`` streams.
    """
    return serve(lambda raw: check(raw, rule, rules), stdin=stdin, stdout=stdout, stderr=stderr)


def serve(
    produce: Callable[[str], str],
    *,
    stdin: Optional[TextIO] = None,
    stdout: Optional[TextIO] = None,
    stderr: Optional[TextIO] = None,
) -> int:
    """Reads all of stdin, passes it to ``produce`` and writes the result to stdout.

    The stream handling and exit codes of :func:`run`: a :class:`PluginError` from
    ``produce`` is printed as one line on stderr and gives 2.
    """
    stdin = stdin if stdin is not None else sys.stdin
    stdout = stdout if stdout is not None else sys.stdout
    stderr = stderr if stderr is not None else sys.stderr
    try:
        raw = _read_all(stdin)
    except Exception as e:  # noqa: BLE001
        stderr.write(f"cannot read input: {e}\n")
        stderr.flush()
        return 2
    try:
        out = produce(raw)
    except PluginError as e:
        stderr.write(f"{e}\n")
        stderr.flush()
        return 2
    try:
        stdout.write(out)
        stdout.flush()
    except Exception as e:  # noqa: BLE001
        stderr.write(f"cannot write output: {e}\n")
        stderr.flush()
        return 2
    return 0
