"""Ranking cases from real mistakes in git history: data/tiers/real_repair_cases.jsonl.

Usage: python research/repair_cases.py [--no-verify] [--limit N]

Reads the mined repairs (data/real/repairs.jsonl: a commit that made a finding disappear) and
negatives (data/real/negatives.jsonl: a commit that introduced one), keeps those whose rule
gives a candidate list (a repair site), and checks each commit out of its full clone in
.cache/hist into a temporary worktree:

- a repair at its parent commit, where the mistake is still there; the answer is a name the
  fix wrote (in its added lines, not its removed ones);
- a negative at the commit itself, where the mistake was just made; the answer is the name it
  replaced (in its removed lines, not its added ones).

`rosfix-bench --site-cases` then finds the finding at that file and line and writes the case
with rosfix's candidates, the site facts and per-candidate verification, exactly like the
corrupted-name cases of tier_cases.py. When no candidate is among those names the case's
answer is "none of these" (the human fix did something else, such as removing the line), and
when several are, the case is left out. Folds are the mined projects' folds.

Repositories cloned only shallowly (.cache/head) lack the parent commits and are skipped.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import defaultdict
from pathlib import Path

from common import CACHE, DATA, EXE, REPO

BENCH = Path(os.environ.get("ROSFIX_BENCH", REPO / "target" / "release" / f"rosfix-bench{EXE}"))
RULES = {"P003", "L001", "T002", "N003", "F004", "C001", "M002", "X004"}
OUT = DATA / "tiers" / "real_repair_cases.jsonl"
NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_.\-/]*")


def diff_names(diff, path):
    """Names on the added and the removed lines of `path` in a unified diff."""
    added, removed, inside = set(), set(), False
    for line in diff.splitlines():
        if line.startswith("diff --git "):
            inside = line.endswith(" b/" + path)
        elif inside and line.startswith("+") and not line.startswith("+++"):
            added |= set(NAME.findall(line[1:]))
        elif inside and line.startswith("-") and not line.startswith("---"):
            removed |= set(NAME.findall(line[1:]))
    return added, removed


def specs():
    """(clone, commit, distro) -> spec lines for rosfix-bench --site-cases."""
    jobs = defaultdict(list)
    for kind in ("repairs", "negatives"):
        for line in open(DATA / "real" / f"{kind}.jsonl", encoding="utf-8"):
            r = json.loads(line)
            clone = CACHE / "hist" / r["repo"].replace("/", "__")
            if not (clone / ".git").exists() and not (clone / "HEAD").exists():
                continue
            if kind == "repairs":
                sites = [(r["rule"], r["file"], r["line"])] if r["rule"] in RULES else []
                commit = r["parent"]
            else:
                sites = [(i["rule"], i["file"], i["line"]) for i in r["introduced"] if i["rule"] in RULES]
                commit = r["sha"]
            for rule, path, ln in sites:
                added, removed = diff_names(r["repair"], path)
                answers = added - removed if kind == "repairs" else removed - added
                jobs[(str(clone), commit, r.get("distro") or "jazzy")].append({
                    "rule": rule, "file": path, "line": ln, "answers": sorted(answers),
                    "op": "real repair" if kind == "repairs" else "real mistake",
                    "repo": r["repo"], "fold": r["fold"], "id": r["id"],
                })
    return jobs


def git(clone, *args):
    return subprocess.run(["git", "-C", clone, *args], capture_output=True, text=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--no-verify", action="store_true")
    ap.add_argument("--limit", type=int)
    a = ap.parse_args()
    jobs = list(specs().items())[: a.limit]
    print(f"{sum(len(s) for _, s in jobs)} sites in {len(jobs)} commits", file=sys.stderr)
    tmp_root = Path(tempfile.mkdtemp(prefix="rosfix-repair-"))
    n = 0
    with open(OUT, "w", encoding="utf-8") as out:
        for i, ((clone, commit, distro), sp) in enumerate(jobs, 1):
            wt = tmp_root / f"wt{i}"
            r = git(clone, "worktree", "add", "--detach", "--force", str(wt), commit)
            if r.returncode:
                print(f"[{i}/{len(jobs)}] {clone} {commit[:10]}: checkout failed: {r.stderr.strip()[:200]}", file=sys.stderr)
                continue
            try:
                spec_file, case_file = tmp_root / "spec.jsonl", tmp_root / "cases.jsonl"
                spec_file.write_text("".join(json.dumps(s) + "\n" for s in sp), encoding="utf-8")
                cmd = [str(BENCH), str(wt), "--site-cases", str(spec_file), "--tier-cases", str(case_file),
                       "--distro", distro]
                if a.no_verify:
                    cmd.append("--no-verify")
                res = subprocess.run(cmd, capture_output=True, text=True, timeout=3600)
                lines = (res.stderr or "").strip().splitlines()
                said = [l for l in lines if "site cases:" in l or "not found:" in l] or lines[-1:] or [""]
                print(f"[{i}/{len(jobs)}] {Path(clone).name} {commit[:10]}:", file=sys.stderr)
                for l in said:
                    print(f"    {l.strip()[:300]}", file=sys.stderr)
                if res.returncode == 0 and case_file.exists():
                    for line in case_file.read_text(encoding="utf-8").splitlines():
                        if line.strip():
                            out.write(line + "\n")
                            n += 1
            finally:
                git(clone, "worktree", "remove", "--force", str(wt))
                git(clone, "worktree", "prune")
    shutil.rmtree(tmp_root, ignore_errors=True)
    print(f"{n} cases -> {OUT}", file=sys.stderr)


if __name__ == "__main__":
    main()
