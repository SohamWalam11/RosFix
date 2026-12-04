import io
import json
import re
import sys

from rosfix_plugin import Finding, RuleInfo, check, check_data
from rosfix_plugin.script import run_script
from rosfix_plugin.testing import InputBuilder, NodeSpec

BASE = InputBuilder().node(NodeSpec("p", "e"))

UNNAMED = """\
from rosfix_plugin import Finding, NodeKind, RuleInfo, log

RULES = [RuleInfo("node-unnamed", "nodes need names", severity="warning")]

def rule(input):
    log(f"checked {len(input.graph.nodes())} nodes")
    return [
        Finding.on(n.declared_at, "node-unnamed", "name it")
        for n in input.graph.nodes()
        if n.name is None and n.kind != NodeKind.CONTAINER
    ]
"""


def payload(source, path="rules/check.py", builder=BASE):
    data = builder.to_dict()
    data["script"] = {"path": path, "source": source}
    return json.dumps(data)


def run_text(text):
    out, err = io.StringIO(), io.StringIO()
    code = run_script(stdin=io.StringIO(text), stdout=out, stderr=err)
    return code, out.getvalue(), err.getvalue()


def test_runs_script_rule_with_rules_and_log():
    code, out, err = run_text(payload(UNNAMED))
    assert (code, err) == (0, "")
    assert json.loads(out) == {
        "findings": [
            {"path": "pkg/launch/test.launch.py", "line": 1, "column": 1, "rule": "node-unnamed", "message": "name it"}
        ],
        "rules": [{"id": "node-unnamed", "summary": "nodes need names", "severity": "warning"}],
        "log": ["checked 1 nodes"],
    }


def test_output_matches_sdk_run_and_dedupes():
    src = "from rosfix_plugin import Finding\n" \
          "def rule(input):\n" \
          "    return [Finding('a.py', 'r', 'one').at(1, 2), Finding('a.py', 'r', 'two').at(1, 2)]\n"

    def rule(_):
        return [Finding("a.py", "r", "one").at(1, 2), Finding("a.py", "r", "two").at(1, 2)]

    code, out, _ = run_text(payload(src))
    assert code == 0
    assert out == check(BASE.to_json(), rule)
    assert [f["message"] for f in json.loads(out)["findings"]] == ["one"]


def test_module_is_named_after_the_stem_with_file_set():
    src = "def rule(input):\n    return []\nassert __name__ == 'my_rule', __name__\nassert __file__ == 'tools/my_rule.py'\n"
    code, out, err = run_text(payload(src, path="tools/my_rule.py"))
    assert (code, out, err) == (0, '{"findings":[]}', "")
    assert "my_rule" not in sys.modules or sys.modules["my_rule"].__file__ == "tools/my_rule.py"


def test_script_does_not_inherit_future_annotations():
    src = "def rule(input: int):\n    return []\nassert rule.__annotations__['input'] is int\n"
    assert run_text(payload(src))[0] == 0


def test_stdlib_name_does_not_replace_the_module():
    src = "import json as j\ndef rule(input):\n    return []\n"
    code, _, _ = run_text(payload(src, path="rules/json.py"))
    assert code == 0 and sys.modules["json"] is json


def test_missing_script_field():
    code, out, err = run_text(BASE.to_json())
    assert (code, out) == (2, "")
    assert err.startswith('input has no "script" field') and err.count("\n") == 1


def test_bad_script_shape():
    data = BASE.to_dict()
    data["script"] = {"path": "x.py", "source": 3}
    code, _, err = run_text(json.dumps(data))
    assert code == 2 and err == '"script.source" of x.py must be a string\n'


def test_not_json_and_not_object():
    assert run_text("nope")[2].startswith("input is not rosfix plugin JSON:")
    assert run_text("[1]")[2] == "input is not rosfix plugin JSON: expected a JSON object\n"


def test_syntax_error_names_path_and_line():
    code, _, err = run_text(payload("def rule(input):\n    return [\n\nx = )\n"))
    assert code == 2
    assert re.fullmatch(r"rules/check\.py:\d+: SyntaxError: .+\n", err)


def test_missing_rule():
    code, _, err = run_text(payload("RULES = []\n"))
    assert (code, err) == (2, "rules/check.py does not define rule(input)\n")


def test_exception_in_rule_points_at_user_file():
    src = "def rule(input):\n    d = {}\n    return d['x']\n"
    code, out, err = run_text(payload(src))
    assert (code, out) == (2, "")
    assert err == "plugin raised KeyError: 'x' at rules/check.py:3\n"


def test_exception_at_module_level_points_at_user_file():
    code, _, err = run_text(payload("import os\nraise ValueError('boom')\n"))
    assert (code, err) == (2, "plugin raised ValueError: boom at rules/check.py:2\n")


def test_bad_rules_value():
    code, _, err = run_text(payload("RULES = ['x']\ndef rule(input):\n    return []\n"))
    assert (code, err) == (2, "rules/check.py: RULES must contain RuleInfo, not str\n")


def test_input_errors_still_use_sdk_messages():
    data = BASE.to_dict()
    data["protocol"] = 999
    data["script"] = {"path": "r.py", "source": "def rule(input):\n    return []\n"}
    code, _, err = run_text(json.dumps(data))
    assert code == 2 and err.startswith("rosfix sent protocol")


def test_check_data_equals_check():
    def rule(inp):
        return [Finding.on(n.declared_at, "r", "m") for n in inp.graph.nodes()]

    infos = [RuleInfo("r", "summary")]
    assert check_data(BASE.to_dict(), rule, infos) == check(BASE.to_json(), rule, infos)
