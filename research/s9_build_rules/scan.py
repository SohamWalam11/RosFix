"""Field scan for new rules: run one rosfix build over the cached corpus and keep only the
findings of the given rules, for hand review.

Each repository in research/.cache/head is analysed on its own with only the agents that
own the rules, so the scan is fast and other rules' findings do not get in the way. The
output is one JSON line per finding (repository, rule, file, line, message) and a summary
per rule; the review verdicts go in a separate file next to it.

    python research/s9_build_rules/scan.py ROSFIX_BIN research/.cache/head OUT.jsonl \
        --agents packaging --rules L014,L015,L016,L017
"""

import argparse
import collections
import json
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor


def scan(rosfix, repo, agents, rules):
    r = subprocess.run(
        [rosfix, "check", repo, "--no-ros", "--format", "json", "--fail-on", "never", "--agents", agents],
        capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=600,
    )
    try:
        diags = json.loads(r.stdout)["diagnostics"]
    except (ValueError, KeyError):
        return None
    return [d for d in diags if d["rule"] in rules]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("rosfix")
    ap.add_argument("corpus")
    ap.add_argument("out")
    ap.add_argument("--agents", required=True)
    ap.add_argument("--rules", required=True)
    ap.add_argument("--jobs", type=int, default=2)
    a = ap.parse_args()
    rules = set(a.rules.split(","))
    repos = sorted(d for d in os.listdir(a.corpus) if os.path.isdir(os.path.join(a.corpus, d)))
    per_rule, failed, n = collections.Counter(), [], 0
    with open(a.out, "w", encoding="utf-8") as out, ThreadPoolExecutor(a.jobs) as pool:
        jobs = {r: pool.submit(scan, a.rosfix, os.path.join(a.corpus, r), a.agents, rules) for r in repos}
        for repo, job in jobs.items():
            try:
                found = job.result()
            except subprocess.TimeoutExpired:
                found = None
            if found is None:
                failed.append(repo)
                continue
            n += 1
            for d in found:
                loc = d["location"]
                out.write(json.dumps({"repo": repo, "rule": d["rule"], "file": loc["file"],
                                      "line": loc["line"], "message": d["message"]}) + "\n")
                per_rule[d["rule"]] += 1
    repos_with = collections.defaultdict(set)
    for line in open(a.out, encoding="utf-8"):
        x = json.loads(line)
        repos_with[x["rule"]].add(x["repo"])
    print(f"{n} repositories analysed, {len(failed)} failed")
    for r in sorted(rules):
        print(f"{r}: {per_rule[r]} findings in {len(repos_with[r])} repositories")


if __name__ == "__main__":
    main()
