"""Pack coverage on the field-study corpus.

For every repository in research/.cache/head: the packages its launch files start nodes from
(Python `Node(package=...)`/`ComposableNode(package=...)`, XML/YAML `<node pkg=...>`/`pkg:`),
minus the packages the repository defines itself (package.xml <name>). Counts, per external
package, how many repositories launch it, and whether the embedded Jazzy pack describes it.

Usage: python -I research/packs/coverage.py [--distro jazzy] [--packs DIR] > research/data/packs/coverage_<date>.md
(--packs: the folder holding <distro>.json.gz; default crates/ros2-safety-lint/packs)
"""

import gzip
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HEAD = ROOT / "research" / ".cache" / "head"

PY = re.compile(r"""(?:Node|ComposableNode|LifecycleNode)\s*\((?:[^()]|\([^()]*\))*?package\s*=\s*['"]([A-Za-z0-9_]+)['"]""", re.S)
XML = re.compile(r"""<(?:node|composable_node)\b[^>]*\bpkg\s*=\s*["']([A-Za-z0-9_]+)["']""")
YAML = re.compile(r"""^\s*-?\s*(?:node|composable_node)\s*:\s*\n(?:\s+\w+\s*:.*\n)*?\s+pkg\s*:\s*["']?([A-Za-z0-9_]+)""", re.M)
NAME = re.compile(r"<name>\s*([A-Za-z0-9_]+)\s*</name>")


def files(repo, suffixes):
    for p in repo.rglob("*"):
        if ".git" in p.parts or not p.is_file():
            continue
        n = p.name.lower()
        if any(n.endswith(s) for s in suffixes):
            try:
                if p.stat().st_size <= 512 * 1024:
                    yield p
            except OSError:
                pass


def main():
    distro = sys.argv[sys.argv.index("--distro") + 1] if "--distro" in sys.argv else "jazzy"
    packs = Path(sys.argv[sys.argv.index("--packs") + 1]) if "--packs" in sys.argv else ROOT / "crates/ros2-safety-lint/packs"
    pack = json.load(gzip.open(packs / f"{distro}.json.gz"))
    in_pack = set(pack["packages"])
    repos_using = defaultdict(set)
    n_repos = n_with_launch = 0
    for repo in sorted(p for p in HEAD.iterdir() if p.is_dir()):
        n_repos += 1
        own = set()
        for f in files(repo, ["package.xml"]):
            m = NAME.search(f.read_text("utf-8", "replace"))
            if m:
                own.add(m.group(1))
        used = set()
        for f in files(repo, [".launch.py", "_launch.py", ".launch.xml", ".launch", ".launch.yaml", ".launch.yml"]):
            t = f.read_text("utf-8", "replace")
            for rx in (PY, XML, YAML):
                used.update(rx.findall(t))
        if used:
            n_with_launch += 1
        for pkg in used - own:
            repos_using[pkg].add(repo.name)
    ranked = sorted(repos_using.items(), key=lambda kv: (-len(kv[1]), kv[0]))
    total_uses = sum(len(v) for v in repos_using.values())
    covered_uses = sum(len(v) for k, v in repos_using.items() if k in in_pack)
    print(f"# Pack coverage on the field-study corpus ({distro} pack)\n")
    print(f"{n_repos} repositories, {n_with_launch} with launch files that start nodes; "
          f"{len(repos_using)} distinct external packages launched; "
          f"{total_uses} (repository, package) launch pairs, {covered_uses} "
          f"({100 * covered_uses / max(total_uses, 1):.1f}%) covered by the pack.\n")
    print("| rank | package | repositories | in pack |\n|---:|---|---:|:---:|")
    for i, (pkg, rs) in enumerate(ranked[:60], 1):
        print(f"| {i} | `{pkg}` | {len(rs)} | {'yes' if pkg in in_pack else '**no**'} |")
    missing = [(k, len(v)) for k, v in ranked if k not in in_pack]
    print(f"\nTop uncovered packages (by repositories): "
          + ", ".join(f"`{k}` ({n})" for k, n in missing[:25]))
    gain = sum(n for _, n in missing[:25])
    print(f"\nCovering these 25 would add {gain} launch pairs: coverage "
          f"{100 * covered_uses / max(total_uses, 1):.1f}% -> {100 * (covered_uses + gain) / max(total_uses, 1):.1f}%.")


if __name__ == "__main__":
    main()
