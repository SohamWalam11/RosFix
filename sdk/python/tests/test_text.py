from rosfix_plugin import At, File, FileKind


def file(text):
    return File("f.py", FileKind.PYTHON, text)


def test_columns_count_characters_not_bytes():
    f = file("ä = 1\n# 🚀 x = '10.0.0.7'\n")
    assert f.find("1") == [At("f.py", 1, 5), At("f.py", 2, 10)]
    assert f.find("10.0") == [At("f.py", 2, 10)]
    assert f.at_offset(f.text.index("x")) == At("f.py", 2, 5)


def test_at_offset_clamps_and_handles_line_ends():
    f = file("ab\ncd")
    assert f.at_offset(0) == At("f.py", 1, 1)
    assert f.at_offset(2) == At("f.py", 1, 3)  # the newline itself
    assert f.at_offset(3) == At("f.py", 2, 1)
    assert f.at_offset(99) == At("f.py", 2, 3)
    assert f.at_offset(-5) == At("f.py", 1, 1)
    assert file("").at_offset(0) == At("f.py", 1, 1)


def test_lines_and_line_text():
    f = file("one\r\ntwo\n\nfour\n")
    assert f.lines() == [(1, "one"), (2, "two"), (3, ""), (4, "four")]
    assert [f.line_text(n) for n in range(0, 6)] == [None, "one", "two", "", "four", None]
    g = file("no newline")
    assert g.lines() == [(1, "no newline")] and g.line_text(1) == "no newline"
    assert file("").lines() == [] and file("").line_text(1) is None


def test_find_is_non_overlapping():
    f = file("aaaa\naa")
    assert f.find("aa") == [At("f.py", 1, 1), At("f.py", 1, 3), At("f.py", 2, 1)]
    assert f.find("") == [] and f.find("zz") == []


def test_tokens_are_maximal_runs():
    f = file("ip: 10.0.0.7 # é9\nport:80")
    toks = f.tokens(lambda c: c.isdigit() or c == ".")
    assert toks == [
        (At("f.py", 1, 5), "10.0.0.7"),
        (At("f.py", 1, 17), "9"),
        (At("f.py", 2, 6), "80"),
    ]
    words = f.tokens(str.isalpha)
    assert words[0] == (At("f.py", 1, 1), "ip") and (At("f.py", 1, 16), "é") in words
