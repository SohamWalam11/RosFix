import io
import json
import re

import pytest

from rosfix_plugin import (
    MAX_LOG_CHARS,
    MAX_LOG_LINES,
    At,
    Finding,
    Fix,
    RuleInfo,
    Severity,
    log,
    run,
)
from rosfix_plugin.testing import InputBuilder, NodeSpec

INPUT = InputBuilder().node(NodeSpec("p", "e")).to_json()


def run_with(rule, text=INPUT, **kw):
    out, err = io.StringIO(), io.StringIO()
    code = run(rule, stdin=io.StringIO(text), stdout=out, stderr=err, **kw)
    return code, out.getvalue(), err.getvalue()


def test_writes_findings_and_omits_unset_keys():
    def rule(inp):
        return [Finding.on(n.declared_at, "node-unnamed", "name it") for n in inp.graph.nodes()]

    code, out, err = run_with(rule)
    assert (code, err) == (0, "")
    assert json.loads(out) == {
        "findings": [
            {"path": "pkg/launch/test.launch.py", "line": 1, "column": 1, "rule": "node-unnamed", "message": "name it"}
        ]
    }
    assert "null" not in out and "rules" not in out and "log" not in out


def test_dedupes_identical_keys_keeping_the_first():
    def rule(_):
        return [
            Finding("a.py", "r", "first").at(1, 2),
            Finding("a.py", "r", "second").at(1, 2),
            Finding("a.py", "r", "other column").at(1, 3),
            Finding("a.py", "other", "other rule").at(1, 2),
            Finding("a.py", "r", "whole file"),
            Finding("a.py", "r", "whole file again"),
            Finding("a.py", "r", "line").at_line(1),
        ]

    code, out, _ = run_with(rule)
    assert code == 0
    assert [f["message"] for f in json.loads(out)["findings"]] == [
        "first", "other column", "other rule", "whole file", "line",
    ]


def test_rejects_other_protocol_with_exit_2():
    code, out, err = run_with(lambda _: [], text='{"protocol":2,"plugin":"t","files":[]}')
    assert code == 2 and out == ""
    assert err == "rosfix sent protocol 2, this plugin supports 1; rebuild it with a newer rosfix-plugin\n"


def test_invalid_json_is_exit_2():
    code, out, err = run_with(lambda _: [], text="{not json")
    assert code == 2 and out == ""
    assert err.startswith("input is not rosfix plugin JSON:") and err.count("\n") == 1


def test_missing_field_is_exit_2():
    code, _, err = run_with(lambda _: [], text='{"protocol":1,"files":[]}')
    assert code == 2
    assert err == "input is not rosfix plugin JSON: input: missing field `plugin`\n"


def test_exception_in_rule_is_one_line_with_location():
    def rule(_):
        raise ValueError("bad\nthing")  # the line reported below

    code, out, err = run_with(rule)
    assert code == 2 and out == ""
    assert re.fullmatch(r"plugin raised ValueError: bad thing at test_run\.py:\d+\n", err)
    line = int(err.rsplit(":", 1)[1])
    assert "raise ValueError" in open(__file__, encoding="utf-8").read().splitlines()[line - 1]


def test_sdk_errors_point_at_the_plugin_line():
    def rule(_):
        return [Finding("a.py", "bad id!", "m")]

    code, _, err = run_with(rule)
    assert code == 2
    m = re.fullmatch(r"plugin raised ValueError: invalid rule id 'bad id!'.* at test_run\.py:(\d+)\n", err)
    assert m
    assert "bad id!" in open(__file__, encoding="utf-8").read().splitlines()[int(m.group(1)) - 1]


@pytest.mark.parametrize("result", [None, ["not a finding"]])
def test_wrong_return_type_is_exit_2(result):
    code, _, err = run_with(lambda _: result)
    assert code == 2 and err.startswith("plugin raised TypeError:")


def test_generator_results_are_accepted():
    code, out, _ = run_with(lambda _: (Finding("a", "r", "m") for _ in range(2)))
    assert code == 0 and len(json.loads(out)["findings"]) == 1


def test_fix_without_edits_is_exit_2():
    code, _, err = run_with(lambda _: [Finding("a", "r", "m").fix(Fix("nothing"))])
    assert code == 2 and "has no edits" in err


def test_rules_metadata_and_log():
    def rule(_):
        log("checked 1 node")
        return []

    rules = [
        RuleInfo("node-unnamed", "nodes need names", severity=Severity.ERROR, url="https://x.test/r"),
        RuleInfo("other", "something"),
    ]
    code, out, _ = run_with(rule, rules=rules)
    assert code == 0
    assert json.loads(out) == {
        "findings": [],
        "rules": [
            {"id": "node-unnamed", "summary": "nodes need names", "severity": "error", "url": "https://x.test/r"},
            {"id": "other", "summary": "something"},
        ],
        "log": ["checked 1 node"],
    }


def test_log_is_capped_and_reset_between_runs():
    def rule(_):
        log("x" * 1000)
        log("two\nlines")
        for i in range(200):
            log(i)
        return []

    _, out, _ = run_with(rule)
    lines = json.loads(out)["log"]
    assert len(lines) == MAX_LOG_LINES
    assert lines[0] == "x" * MAX_LOG_CHARS
    assert lines[1:3] == ["two", "lines"]
    assert lines[-1] == str(MAX_LOG_LINES - 4)

    log("stale line from outside a run")
    _, out, _ = run_with(lambda _: [])
    assert "log" not in json.loads(out)


def test_related_and_fix_serialization():
    def rule(_):
        fix = Fix("name the node").replace(At("l.py", 3, 5), At("l.py", 3, 9), "Node(name='x')")
        fix.replace(At("l.py", 1, 1), At("l.py", 1, 1), "# hi\n")
        return [
            Finding("l.py", "r.1", "msg")
            .at(3, 5)
            .severity("info")
            .help("help text")
            .related(At("n.cpp", 7, 3), "publisher here")
            .related("other.yaml", "whole file")
            .fix(fix)
        ]

    _, out, _ = run_with(rule)
    assert json.loads(out)["findings"] == [{
        "path": "l.py",
        "line": 3,
        "column": 5,
        "rule": "r.1",
        "message": "msg",
        "severity": "info",
        "help": "help text",
        "related": [
            {"path": "n.cpp", "line": 7, "column": 3, "message": "publisher here"},
            {"path": "other.yaml", "message": "whole file"},
        ],
        "fix": {
            "description": "name the node",
            "edits": [
                {"path": "l.py", "line": 3, "column": 5, "end_line": 3, "end_column": 9, "text": "Node(name='x')"},
                {"path": "l.py", "line": 1, "column": 1, "end_line": 1, "end_column": 1, "text": "# hi\n"},
            ],
        },
    }]


def test_non_ascii_output_round_trips():
    _, out, _ = run_with(lambda _: [Finding("ä.py", "r", "Grüße 🚀")])
    assert json.loads(out)["findings"][0] == {"path": "ä.py", "rule": "r", "message": "Grüße 🚀"}


def test_reads_bytes_from_a_binary_stdin():
    class Stdin:
        buffer = io.BytesIO(INPUT.replace("test.launch.py", "tést.launch.py").encode("utf-8"))

    out, err = io.StringIO(), io.StringIO()
    code = run(lambda i: [Finding.on(n.declared_at, "r", "m") for n in i.graph.nodes()],
               stdin=Stdin(), stdout=out, stderr=err)
    assert code == 0
    assert json.loads(out.getvalue())["findings"][0]["path"] == "pkg/launch/tést.launch.py"
