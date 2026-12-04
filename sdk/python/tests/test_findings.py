import pytest

from rosfix_plugin import MAX_RELATED, At, Finding, Fix, RuleInfo, Severity


def test_builder_and_accessors():
    f = Finding.on(At("a.py", 4, 2), "my-rule", "message").severity(Severity.ERROR).help("h")
    assert (f.path, f.line, f.column, f.rule, f.message) == ("a.py", 4, 2, "my-rule", "message")
    assert f.severity_override == "error" and f.help_text == "h"
    assert f.key() == ("a.py", 4, 2, "my-rule")
    whole = f.at_line(9)
    assert whole is f and (f.line, f.column) == (9, None)
    assert Finding("a", "r", "m") == Finding("a", "r", "m")
    assert Finding("a", "r", "m") != Finding("a", "r", "m").at(1, 1)


@pytest.mark.parametrize("rule", ["", "x" * 65, "has space", "ümlaut", "a/b", None])
def test_invalid_rule_ids(rule):
    with pytest.raises(ValueError):
        Finding("a", rule, "m")


@pytest.mark.parametrize("rule", ["a", "x" * 64, "A-z_0.9"])
def test_valid_rule_ids(rule):
    assert Finding("a", rule, "m").rule == rule


def test_invalid_values_raise():
    f = Finding("a", "r", "m")
    for bad in (lambda: f.at(0, 1), lambda: f.at(1, 0), lambda: f.at_line(-1), lambda: f.at(True, 1)):
        with pytest.raises(ValueError):
            bad()
    with pytest.raises(ValueError):
        f.severity("fatal")
    with pytest.raises(ValueError):
        Finding("a", "r", "")
    with pytest.raises(TypeError):
        f.fix("not a fix")
    with pytest.raises(ValueError):
        RuleInfo("bad id", "s")
    with pytest.raises(ValueError):
        RuleInfo("ok", "s", severity="loud")


def test_related_is_capped():
    f = Finding("a", "r", "m")
    for i in range(MAX_RELATED):
        f.related(At("b", i + 1, 1), "x")
    with pytest.raises(ValueError, match="at most 10"):
        f.related("b", "one too many")
    assert len(f.related_locations) == MAX_RELATED


def test_fix_validation():
    with pytest.raises(ValueError, match="two files"):
        Fix("d").replace(At("a", 1, 1), At("b", 1, 2), "x")
    with pytest.raises(ValueError, match="ends before"):
        Fix("d").replace(At("a", 2, 1), At("a", 1, 9), "x")
    fix = Fix("d").replace(At("a", 1, 1), At("a", 1, 1), "ins")
    assert Finding("a", "r", "m").fix(fix).suggested_fix == fix
