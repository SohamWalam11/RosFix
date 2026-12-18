"""Real repair cases from mined commits: nothing synthetic.

Input: the candidate files of s1_mined/mine.py (data/s1, s11, s12, s13, s14 *_candidates.jsonl).
Every case is a real commit in a real ROS 2 repository, replayed with rosfix on its parent and
on itself:

- data/real/repairs.jsonl: one line per finding that the commit made disappear. The finding is
  the failure (rule, file, line, message at the parent commit); the commit's own diff is the
  repair. `introduced` lists findings the same commit added (an imperfect real repair).
- data/real/negatives.jsonl: hard negatives, real fix-like commits ("fix the launch file",
  "add missing depend", ...) that changed configuration but removed no finding and added at
  least one. These are realistic but incorrect repairs, written by people, not generated.

Deduplication: a repair is the commit's changed lines (+/-, whitespace collapsed, no hunk
headers). Cases with the same (project, rule, message, repair) are one case: backports,
cherry-picks and forks of the same fix keep only the oldest commit. The project is the
GitHub fork root (`source` of a fork), and renamed repositories resolve to their current name,
so a fork and its upstream are one project.

Splits: fold = hash(project) % 5. A project, with all its forks, is in exactly one fold, so
training and evaluation never share a repository. The fold is in every line; the build
checks the property and fails if it does not hold.

Issue and PR links: `#123`, `owner/repo#123` and GitHub issue/PR URLs in the commit message.
`--prs` also asks GitHub which pull requests contain each commit (one API call per commit).

Reverted repairs: `--reverts` asks GitHub's commit search, for each kept commit, whether a later
commit in the same repository says "This reverts commit <sha>" (git's own revert message). A
repair its developers reverted is a real fix that turned out wrong: it moves to the negatives
with `"reverted_by"`. Answers are cached in data/real/reverts.json (30 searches a minute).

Usage: python research/s13_real/build.py [--prs] [--reverts]
Needs `gh` (logged in) for the repository lookup, cached in data/real/repos.json.
"""

import argparse
import hashlib
import json
import re
import subprocess
import sys
import time
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from common import DATA, load_jsonl  # noqa: E402

# s14 is the GitHub topic corpus (distro "github" in every row): those repositories are also
# pretraining text, so evaluations of pretrained tiers should leave their repairs out.
SOURCES = ["s1_candidates.jsonl", "s11_candidates.jsonl", "s12_candidates.jsonl",
           "s13_candidates.jsonl", "s14_candidates.jsonl"]
OUT = DATA / "real"
FOLDS = 5
ISSUE_RE = re.compile(r"(?:(?<![\w/])([\w.-]+/[\w.-]+))?#(\d+)\b"
                      r"|github\.com/([\w.-]+/[\w.-]+)/(?:issues|pull)/(\d+)")


def gh_json(args):
    r = subprocess.run(["gh", *args], capture_output=True, text=True, encoding="utf-8")
    return json.loads(r.stdout) if r.returncode == 0 and r.stdout.strip() else None


def resolve_repos(names):
    """name -> {"name": current full name, "root": fork root}, cached; None if gone."""
    cache_file = OUT / "repos.json"
    cache = json.loads(cache_file.read_text()) if cache_file.exists() else {}
    todo = sorted(n for n in names if n not in cache)
    for i, n in enumerate(todo, 1):
        d = gh_json(["api", f"repos/{n}"])
        cache[n] = d and {"name": d["full_name"],
                          "root": (d.get("source") or {}).get("full_name") or d["full_name"]}
        if i % 50 == 0 or i == len(todo):
            print(f"repos {i}/{len(todo)}", file=sys.stderr)
            cache_file.write_text(json.dumps(cache, indent=1, sort_keys=True))
    return cache


def reverts_of(commits):
    """(repo, sha) -> shas of later commits that revert it, from GitHub commit search; cached."""
    cache_file = OUT / "reverts.json"
    cache = json.loads(cache_file.read_text()) if cache_file.exists() else {}
    todo = sorted({f"{repo}@{sha}" for repo, sha in commits} - set(cache))
    for i, key in enumerate(todo, 1):
        repo, sha = key.split("@")
        for _ in range(6):
            r = subprocess.run(["gh", "api", "-X", "GET", "search/commits",
                                "-f", f'q=repo:{repo} "This reverts commit {sha}"',
                                "--jq", "[.items[].sha]"],
                               capture_output=True, text=True, encoding="utf-8")
            if r.returncode == 0:
                # The search also matches the commit itself (by its sha): keep only others.
                cache[key] = [s for s in json.loads(r.stdout or "[]") if s != sha]
                break
            if "422" in r.stderr or "not found" in r.stderr.lower():  # repository gone or private
                cache[key] = []
                break
            time.sleep(65)  # search: 30 requests a minute, plus network trouble
        time.sleep(2.1)
        if i % 50 == 0 or i == len(todo):
            print(f"reverts {i}/{len(todo)}", file=sys.stderr)
            cache_file.write_text(json.dumps(cache, indent=1, sort_keys=True))
    return cache


def split_message(diff):
    """mine.py stores `git show --format=%B`: the message, then the diff."""
    i = diff.find("\ndiff --git ")
    return (diff, "") if i < 0 else (diff[:i], diff[i + 1:])


def repair_key(patch):
    lines = []
    for l in patch.splitlines():
        if l.startswith(("+++", "---")) or not l[:1] in "+-":
            continue
        body = " ".join(l[1:].split())
        if body:
            lines.append(l[0] + body)
    return "\n".join(lines)


def links(repo, message):
    out = set()
    for m in ISSUE_RE.finditer(message):
        other, num, url_repo, url_num = m.groups()
        if num:
            out.add(f"{other or repo}#{num}")
        else:
            out.add(f"{url_repo}#{url_num}")
    return sorted(out)


def fold_of(project):
    return int(hashlib.sha1(project.lower().encode()).hexdigest(), 16) % FOLDS


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--prs", action="store_true", help="look up the PRs of each kept commit")
    ap.add_argument("--reverts", action="store_true",
                    help="move repairs a later commit reverted to the negatives")
    a = ap.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)

    commits, seen_sha = [], set()
    for f in SOURCES:
        if (DATA / f).exists():
            for c in load_jsonl(DATA / f):
                if c["sha"] not in seen_sha and not c.get("error") and not c.get("diff_truncated"):
                    seen_sha.add(c["sha"])
                    commits.append(c)
    commits.sort(key=lambda c: c["date"])  # the oldest copy of a repeated fix is kept
    repos = resolve_repos({c["repo"] for c in commits})

    repairs, negatives, seen = [], [], set()
    dropped = Counter()
    for c in commits:
        meta = repos.get(c["repo"])
        if not meta:
            dropped["repository gone"] += 1
            continue
        message, patch = split_message(c["diff"])
        key = repair_key(patch)
        if not key:
            dropped["empty diff"] += 1
            continue
        project = meta["root"]
        base = {
            "repo": meta["name"], "project": project, "fold": fold_of(project),
            "sha": c["sha"], "parent": c["parent"], "date": c["date"], "distro": c["distro"],
            "subject": c["subject"], "message": message.strip(), "links": links(meta["name"], message),
            "files": c["files"], "repair": patch,
        }
        if c["disappeared"]:
            for f in c["disappeared"]:
                dedup = (project.lower(), f["rule"], f["message"], key)
                if dedup in seen:
                    dropped["duplicate repair"] += 1
                    continue
                seen.add(dedup)
                repairs.append({
                    "id": f"{meta['name']}@{c['sha'][:10]}:{f['fp']}", **base,
                    "rule": f["rule"], "severity": f["severity"], "file": f["file"],
                    "line": f["line"], "finding": f["message"], "rosfix_has_fix": f["has_fix"],
                    "introduced": [{k: g[k] for k in ("rule", "file", "line", "message")}
                                   for g in c["appeared"]],
                })
        elif c["appeared"]:
            dedup = (project.lower(), "negative", key)
            if dedup in seen:
                dropped["duplicate negative"] += 1
                continue
            seen.add(dedup)
            negatives.append({
                "id": f"{meta['name']}@{c['sha'][:10]}", **base,
                "introduced": [{k: g[k] for k in ("rule", "file", "line", "message")}
                               for g in c["appeared"]],
            })
        else:
            dropped["no finding changed"] += 1

    if a.reverts:
        rev = reverts_of({(r["repo"], r["sha"]) for r in repairs + negatives})
        kept = []
        for r in repairs:
            by = rev.get(f"{r['repo']}@{r['sha']}")
            if by:
                # The finding it removed comes back with the revert: a wrong repair.
                negatives.append({**r, "reverted_by": by})
                dropped["repair reverted (now a negative)"] += 1
            else:
                kept.append(r)
        repairs = kept
        for r in negatives:
            by = rev.get(f"{r['repo']}@{r['sha']}")
            if by:
                r["reverted_by"] = by

    if a.prs:
        for i, r in enumerate(repairs + negatives, 1):
            prs = gh_json(["api", f"repos/{r['repo']}/commits/{r['sha']}/pulls",
                           "--jq", "[.[].number]"]) or []
            r["links"] = sorted(set(r["links"]) | {f"{r['repo']}#{n}" for n in prs})
            if i % 100 == 0:
                print(f"prs {i}/{len(repairs) + len(negatives)}", file=sys.stderr)

    # Repository-disjoint folds: every project in exactly one fold, across both files.
    project_folds = {}
    for r in repairs + negatives:
        assert project_folds.setdefault(r["project"].lower(), r["fold"]) == r["fold"], r["project"]

    for name, rows in (("repairs.jsonl", repairs), ("negatives.jsonl", negatives)):
        with open(OUT / name, "w", encoding="utf-8") as fh:
            for r in rows:
                fh.write(json.dumps(r, ensure_ascii=False) + "\n")

    folds = Counter(r["fold"] for r in repairs)
    rules = Counter(r["rule"] for r in repairs)
    stats = [
        f"commits read: {len(commits)} (unique, not truncated, replayed without error)",
        f"repairs: {len(repairs)} from {len({r['sha'] for r in repairs})} commits, "
        f"{len({r['project'] for r in repairs})} projects",
        f"negatives: {len(negatives)} from {len({r['project'] for r in negatives})} projects "
        f"({sum('reverted_by' in r for r in negatives)} reverted by a later commit)",
        f"with issue/PR link: {sum(bool(r['links']) for r in repairs)} repairs, "
        f"{sum(bool(r['links']) for r in negatives)} negatives",
        f"dropped: {dict(dropped)}",
        f"repairs per fold: {dict(sorted(folds.items()))}",
        f"projects per fold: {dict(sorted(Counter(project_folds.values()).items()))}",
        f"rules: {dict(rules.most_common())}",
    ]
    (OUT / "stats.txt").write_text("\n".join(stats) + "\n")
    print("\n".join(stats))


if __name__ == "__main__":
    main()
