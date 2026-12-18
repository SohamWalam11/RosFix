"""Real-context ranking cases for the assist tiers, from the rosdistro corpus.

Usage: python research/tier_cases.py [--workers 1] [--limit N]
Runs `rosfix-bench --tier-cases` (set ROSFIX_BENCH, default target/release/rosfix-bench) on
every repository of data/corpus_jazzy.json and data/corpus_extra.json that has a clone in
.cache/head, one repository per run, and writes data/tiers/real/<repo>.jsonl. Finished
repositories are skipped, so the script resumes after an interruption. Then concatenates
everything, in repository order, into data/tiers/real_cases.jsonl.

GitHub-only repositories (corpus_github.json) are left out by default: they are the tiers'
pretraining text, and a tier encoder must not have seen the files its cases come from.
`--github` mines them separately, into data/tiers/real_github/ and
data/tiers/real_cases_github.jsonl, for the built-in ranker (`rosfix-train`), which has no
pretraining. Cases identical to an earlier one (same rule, name, options and source lines, as
in forks and vendored copies) are written once, and GitHub cases already in
real_cases.jsonl are left out.

Each repository is analysed for its ROS distribution: `jazzy` for corpus_jazzy.json, the
listed one for corpus_extra.json (humble, rolling, iron, kilted), the knowledge packs' one for
the GitHub repositories. `--suffix v2` writes to data/tiers/real_v2/ and real_cases_v2.jsonl
(and real_github_v2/, real_cases_github_v2.jsonl), leaving earlier runs untouched.
`--no-verify` skips the per-candidate re-analysis (much faster, no `verify` field).
"""

import argparse
import json
import os
import sys
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

from common import CACHE, DATA, EXE, REPO, run

BENCH = Path(os.environ.get("ROSFIX_BENCH", REPO / "target" / "release" / f"rosfix-bench{EXE}"))
OUT = DATA / "tiers" / "real"


def key(line):
    v = json.loads(line)
    return (v.get("rule"), v.get("current"), v.get("target"), tuple(v.get("options") or ()), v.get("context"))


def one(repo, out, distro, verify=True):
    src = CACHE / "head" / repo.replace("/", "__")
    dest = out / (repo.replace("/", "__") + ".jsonl")
    tmp = dest.with_suffix(".tmp")
    cmd = [str(BENCH), str(src), "--tier-cases", str(tmp), "--distro", distro]
    if not verify:
        cmd.append("--no-verify")
    r = run(cmd, timeout=6 * 3600)
    last = (r.stderr or "").strip().splitlines()[-1:] or [""]
    if r.returncode != 0:
        tmp.unlink(missing_ok=True)
        return repo, f"error {r.returncode}: {last[0][:200]}"
    if tmp.exists():
        tmp.replace(dest)
    else:
        dest.write_text("", encoding="utf-8")  # no case in this repository
    return repo, last[0][:200]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--workers", type=int, default=1)
    ap.add_argument("--limit", type=int)
    ap.add_argument("--github", action="store_true", help="mine the GitHub-only corpus instead")
    ap.add_argument("--suffix", default="", help="suffix for the output directory and file, e.g. v2")
    ap.add_argument("--no-verify", action="store_true", help="skip the per-candidate re-analysis")
    a = ap.parse_args()
    distro_of = {}

    def corpus(*names):
        out = set()
        for name in names:
            for r in json.loads((DATA / name).read_text(encoding="utf-8"))["repos"]:
                out.add(r["repo"])
                d = r.get("distro")
                distro_of.setdefault(r["repo"], "jazzy" if d in (None, "github") else d)
                if d == "github":
                    distro_of[r["repo"]] = r.get("packs") or "jazzy"
        return out

    base = corpus("corpus_jazzy.json", "corpus_extra.json")
    if a.github:
        repos = corpus("corpus_github.json") - base
        out, combined = DATA / "tiers" / "real_github", DATA / "tiers" / "real_cases_github.jsonl"
    else:
        repos = base
        out, combined = OUT, DATA / "tiers" / "real_cases.jsonl"
    if a.suffix:
        out = out.with_name(f"{out.name}_{a.suffix}")
        combined = combined.with_name(f"{combined.stem}_{a.suffix}.jsonl")
    out.mkdir(parents=True, exist_ok=True)
    repos = sorted(repos, key=str.lower)
    have = [r for r in repos if (CACHE / "head" / r.replace("/", "__") / ".git").exists()]
    todo = [r for r in have if not (out / (r.replace("/", "__") + ".jsonl")).exists()][: a.limit]
    print(f"{len(repos)} repositories, {len(have)} cloned, {len(todo)} to do", file=sys.stderr)
    with ThreadPoolExecutor(a.workers) as ex:
        futs = [ex.submit(one, r, out, distro_of.get(r, "jazzy"), not a.no_verify) for r in todo]
        for i, f in enumerate(as_completed(futs), 1):
            repo, msg = f.result()
            print(f"[{i}/{len(todo)}] {repo}: {msg}", file=sys.stderr)
    seen = set()
    if a.github:
        base_file = DATA / "tiers" / (f"real_cases_{a.suffix}.jsonl" if a.suffix else "real_cases.jsonl")
        if base_file.exists():
            seen = {key(l) for l in base_file.read_text(encoding="utf-8").splitlines() if l.strip()}
    n = dup = 0
    with open(combined, "w", encoding="utf-8") as w:
        for r in have:
            p = out / (r.replace("/", "__") + ".jsonl")
            if p.exists():
                for line in p.read_text(encoding="utf-8").splitlines():
                    if not line.strip():
                        continue
                    k = key(line)
                    if k in seen:
                        dup += 1
                        continue
                    seen.add(k)
                    w.write(line + "\n")
                    n += 1
    print(f"{n} cases ({dup} duplicates left out) -> {combined}", file=sys.stderr)


if __name__ == "__main__":
    main()
