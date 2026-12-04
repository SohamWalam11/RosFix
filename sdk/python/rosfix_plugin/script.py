"""Running a plain ``.py`` rule file: the logic of the generic Python runtime component.

rosfix runs the runtime component (``sdk/python/runtime``) with the normal plugin input
plus one extra top-level field::

    "script": {"path": "rules/check.py", "source": "<the file's text>"}

The script is executed as a fresh module and must define ``rule(input)``; it may define
``RULES``, an iterable of :class:`~rosfix_plugin.RuleInfo`. The rest of the input is
then evaluated exactly as :func:`rosfix_plugin.run` does.
"""

from __future__ import annotations

import os
import sys
import types
from typing import Any, Optional, TextIO

from .findings import RuleInfo
from .runner import PluginError, Rule, _describe, check_data, parse_json, serve

SCRIPT_FIELD = "script"


def _take_script(data: Any) -> tuple:
    """Removes ``script`` from the decoded input and returns its ``(path, source)``."""
    if not isinstance(data, dict):
        raise PluginError("input is not rosfix plugin JSON: expected a JSON object")
    script = data.pop(SCRIPT_FIELD, None)
    if script is None:
        raise PluginError(
            'input has no "script" field; the Python runtime needs {"path", "source"} of the rule file'
        )
    if not isinstance(script, dict):
        raise PluginError('"script" must be an object with "path" and "source"')
    path, source = script.get("path"), script.get("source")
    if not isinstance(path, str) or not path:
        raise PluginError('"script.path" must be a non-empty string')
    if not isinstance(source, str):
        raise PluginError(f'"script.source" of {path} must be a string')
    return path, source


def _module_name(path: str) -> str:
    """The file stem: ``rules/check.py`` -> ``check``."""
    stem = os.path.splitext(os.path.basename(path.replace("\\", "/")))[0]
    return stem or "script"


def load_script(path: str, source: str) -> tuple:
    """Compiles and executes ``source`` as a new module named after the file stem.

    Returns ``(rule, rules)``: the module's ``rule`` and its ``RULES`` as a list (empty
    if not defined). Code is compiled under ``path``, so tracebacks name the user's file
    and line. Raises :class:`PluginError` with one line on any failure.
    """
    try:
        code = compile(source, path, "exec", dont_inherit=True)
    except SyntaxError as e:
        where = f"{path}:{e.lineno}" if e.lineno else path
        raise PluginError(f"{where}: {type(e).__name__}: {e.msg}") from None
    except ValueError as e:  # e.g. a NUL byte in the source
        raise PluginError(f"{path}: cannot compile: {e}") from None

    name = _module_name(path)
    module = types.ModuleType(name)
    module.__file__ = path
    # Registered so dataclasses, pickle and friends can find it, unless the name is
    # already taken (a script called json.py must not replace the json module).
    registered = name not in sys.modules
    if registered:
        sys.modules[name] = module
    try:
        exec(code, module.__dict__)
    except Exception as e:  # noqa: BLE001 - reported as one line, never a crash
        if registered:
            sys.modules.pop(name, None)
        raise PluginError(_describe(e)) from e

    rule = getattr(module, "rule", None)
    if not callable(rule):
        raise PluginError(f"{path} does not define rule(input)")
    return rule, _rules_of(module, path)


def _rules_of(module: types.ModuleType, path: str) -> list:
    """The module's ``RULES``, checked to be :class:`RuleInfo` values."""
    declared = getattr(module, "RULES", None)
    if declared is None:
        return []
    try:
        rules = list(declared)
    except TypeError:
        raise PluginError(f"{path}: RULES must be a list of RuleInfo") from None
    for r in rules:
        if not isinstance(r, RuleInfo):
            raise PluginError(f"{path}: RULES must contain RuleInfo, not {type(r).__name__}")
    return rules


def check_script(json_text: str) -> str:
    """Parses the runtime input, runs its script's rule and returns the output JSON.

    Raises :class:`PluginError` on failure; :func:`run_script` prints that and exits 2.
    """
    data = parse_json(json_text)
    path, source = _take_script(data)
    rule: Rule
    rule, rules = load_script(path, source)
    return check_data(data, rule, rules)


def run_script(
    *,
    stdin: Optional[TextIO] = None,
    stdout: Optional[TextIO] = None,
    stderr: Optional[TextIO] = None,
) -> int:
    """:func:`rosfix_plugin.run` for the Python runtime: the rule comes from ``script``.

    Returns the exit code: 0 on success, 2 after one line on stderr on any error.
    """
    return serve(check_script, stdin=stdin, stdout=stdout, stderr=stderr)
