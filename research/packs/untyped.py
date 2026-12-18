"""How many untyped pack parameters could get a type from their own source.

Signals, both from the package's C++ sources (tests excluded):
  read-back   get_parameter("name").as_bool() / as_double() / as_int() / as_string() / ..._array()
  variable    declare_parameter("name", ident): the type of ident's declaration in the same file
              or its headers (bool, int, double, float, std::string, std::vector<...>)

Usage: python -I research/packs/untyped.py [--distro jazzy]
"""

import gzip
import json
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / ".packs-src"
AS = {"as_bool": "Bool", "as_int": "Int", "as_double": "Double", "as_string": "Str",
      "as_bool_array": "BoolArray", "as_integer_array": "IntArray", "as_double_array": "DoubleArray",
      "as_string_array": "StrArray", "as_byte_array": "ByteArray"}
CTYPE = [(r"bool", "Bool"), (r"(?:int|int64_t|int32_t|long|size_t|unsigned)", "Int"),
         (r"(?:double|float)", "Double"), (r"std::string", "Str"),
         (r"std::vector<\s*std::string\s*>", "StrArray"), (r"std::vector<\s*(?:double|float)\s*>", "DoubleArray"),
         (r"std::vector<\s*(?:int|int64_t|long)\s*>", "IntArray"), (r"std::vector<\s*bool\s*>", "BoolArray")]


def main():
    distro = sys.argv[sys.argv.index("--distro") + 1] if "--distro" in sys.argv else "jazzy"
    pack = json.load(gzip.open(ROOT / "crates/ros2-safety-lint/packs" / f"{distro}.json.gz"))
    files = [p for p in (SRC / distro).rglob("*") if p.suffix in (".cpp", ".hpp", ".h", ".cc")
             and "test" not in p.parts and p.is_file()]
    text = "\n".join(p.read_text("utf-8", "replace") for p in files)
    untyped = Counter()
    found = Counter()
    how = Counter()
    for pk, pp in pack["packages"].items():
        for kind in ("executables", "components"):
            for node in pp.get(kind, {}).values():
                for x in node["params"]:
                    if x["ty"] != "Unknown" or "Exact" not in x["name"]:
                        continue
                    name = x["name"]["Exact"]
                    untyped[pk] += 1
                    q = re.escape(name)
                    m = re.search(r'get_parameter\(\s*"' + q + r'"\s*\)\s*\.\s*(as_\w+)\s*\(', text)
                    if m and m.group(1) in AS:
                        found[pk] += 1
                        how["read-back"] += 1
                        continue
                    m = re.search(r'declare_parameter\(\s*"' + q + r'"\s*,\s*([A-Za-z_][\w.]*?)\s*[,)]', text)
                    if m:
                        ident = re.escape(m.group(1).split(".")[-1])
                        for rx, ty in CTYPE:
                            if re.search(r"\b" + rx + r"\s+" + ident + r"\s*[;={]", text):
                                found[pk] += 1
                                how["variable"] += 1
                                break
    total = sum(untyped.values())
    got = sum(found.values())
    print(f"{distro}: {total} untyped exact-name parameters; {got} ({100 * got / max(total, 1):.0f}%) "
          f"typable from source ({dict(how)})")
    for pk, n in untyped.most_common(10):
        print(f"  {pk}: {found[pk]}/{n}")


if __name__ == "__main__":
    main()
