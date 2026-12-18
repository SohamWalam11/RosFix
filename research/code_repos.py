"""Find ROS 2 repositories by their files, not their topics: GitHub code search for package.xml
files that use ament (ROS 2's build system).

Usage: python research/code_repos.py [--min-stars 1] [--limit 3000] [--finish]
Needs the GitHub CLI (`gh`, logged in). Code search answers at most 1,000 results per query
and 10 queries a minute, so each query is split into file-size ranges, halving a range until
it holds under 1,000 files; finished ranges go to data/code_repos_progress.jsonl, so a
rerun resumes. The repositories found are then looked up in batches of 100 (GraphQL)
for stars, license, size, fork and archived. Repositories already in any data/corpus_*.json,
forks, archived ones and ones over `--max-mb` are left out; the most-starred `--limit` with at
least `--min-stars` are written to data/corpus_code.json in the corpus format (jazzy packs).

Like corpus_github.json, these repositories are pretraining text: research/tier_cases.py does
not take ranking cases from them.
"""

import argparse
import json
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor

from common import DATA

QUERIES = ["ament_cmake filename:package.xml", "ament_python filename:package.xml"]
PROGRESS = DATA / "code_repos_progress.jsonl"
DETAILS = DATA / "code_repos_details.jsonl"
MAX_SIZE = 20_000  # bytes; package.xml files are small, the rest go in one open range


def gh(args, retries=12):
    for _ in range(retries):
        try:
            r = subprocess.run(["gh", "api", *args], capture_output=True, text=True, encoding="utf-8")
        except OSError:  # WinError 1455: no memory left to start gh; wait for it to free up
            time.sleep(65)
            continue
        if r.returncode == 0:
            return json.loads(r.stdout)
        err = r.stderr.lower()
        if any(k in err for k in ("rate limit", "secondary", "429", "try again", "502", "503",
                                     "error connecting", "timeout", "forcibly closed",
                                     "connection reset", "dial tcp", "read tcp", "connectex",
                                     "wsarecv", "eof", "cannot allocate memory",
                                     "out of memory")):
            time.sleep(65)
            continue
        raise SystemExit(f"gh api failed: {r.stderr.strip()[:300]}")
    raise SystemExit("gh api: still rate limited")


def code_page(q, page):
    time.sleep(6.5)  # code search: 10 requests a minute
    return gh(["-X", "GET", "search/code", "-f", f"q={q}", "-f", "per_page=100", "-f", f"page={page}"])


def spans(done):
    """(base query, lo, hi) of every finished range; hi is None for the open `size:>=lo` one."""
    if "_spans" not in spans.__dict__ or spans._n != len(done):
        rows = []
        for key in done:
            base, _, size = key.rpartition(" size:")
            if size.startswith(">="):
                rows.append((base, int(size[2:]), None))
            else:
                l, _, h = size.partition("..")
                rows.append((base, int(l), int(h)))
        spans._spans, spans._n = rows, len(done)
    return spans._spans


def search(base, lo, hi, out, done):
    """All repositories with a matching file of lo..hi bytes, splitting the range if needed.
    Finished ranges are appended to PROGRESS, so an interrupted search resumes where it was."""
    size = f"size:{lo}..{hi}" if hi is not None else f"size:>={lo}"
    if f"{base} {size}" in done:
        out.update(done[f"{base} {size}"])
        return
    # A finished range strictly inside this one means an earlier run already split it (the
    # split point is fixed), so a resumed search goes down without asking GitHub again.
    if hi is not None and hi > lo and any(
        b == base and lo <= l and (h is not None and h <= hi) and (l, h) != (lo, hi)
        for b, l, h in spans(done)
    ):
        mid = (lo + hi) // 2
        search(base, lo, mid, out, done)
        search(base, mid + 1, hi, out, done)
        return
    first = code_page(f"{base} {size}", 1)
    total = first["total_count"]
    if total >= 1000 and hi is not None and hi > lo:
        mid = (lo + hi) // 2
        search(base, lo, mid, out, done)
        search(base, mid + 1, hi, out, done)
        return
    items, page = first["items"], 1
    while len(items) < min(total, 1000) and page < 10:
        page += 1
        got = code_page(f"{base} {size}", page)["items"]
        if not got:
            break
        items += got
    names = sorted({it["repository"]["full_name"] for it in items})
    out.update(names)
    with open(PROGRESS, "a", encoding="utf-8") as f:
        f.write(json.dumps({"query": f"{base} {size}", "repos": names}) + "\n")
    print(f"{base} {size}: {total} files, {len(out)} repositories so far")


def details_batch(batch):
    """One GraphQL query for up to 100 repositories: {lowercase name: fields}."""
    parts = []
    for j, n in enumerate(batch):
        owner, name = n.split("/", 1)
        parts.append(f'r{j}: repository(owner: {json.dumps(owner)}, name: {json.dumps(name)}) '
                     "{ nameWithOwner stargazerCount isFork isArchived diskUsage "
                     "licenseInfo { spdxId } defaultBranchRef { name } }")
    # A batch with a deleted repository still answers (exit 1, partial data); no answer at
    # all (gh could not start, or the network dropped) is retried, not taken as empty.
    for _ in range(12):
        try:
            r = subprocess.run(["gh", "api", "graphql", "-f", "query={" + " ".join(parts) + "}"],
                               capture_output=True, text=True, encoding="utf-8")
        except OSError:
            time.sleep(65)
            continue
        try:
            data = json.loads(r.stdout).get("data") or {}
            break
        except json.JSONDecodeError:  # empty, or an HTML error page (502) instead of JSON
            time.sleep(65)
    else:
        raise SystemExit(f"gh api graphql: no answer for a batch starting {batch[0]}")
    # Keyed by the name asked for (alias rN), so a renamed repository is still matched.
    return {batch[int(k[1:])].lower(): v for k, v in data.items() if v}


def details(names, workers=6):
    """Stars, license, size (KB), fork, archived and default branch, 100 repositories a query,
    `workers` queries at once. Answers are kept in DETAILS, so a rerun asks only for new names;
    a repository GitHub no longer has is kept as null and not asked for again."""
    cache = {}
    if DETAILS.exists():
        for line in DETAILS.read_text(encoding="utf-8").splitlines():
            try:
                cache.update(json.loads(line))
            except json.JSONDecodeError:
                continue
    todo = sorted(n for n in names if n.lower() not in cache)
    batches = [todo[i:i + 100] for i in range(0, len(todo), 100)]
    print(f"details: {len(names) - len(todo)} cached, {len(todo)} to ask in {len(batches)} queries")
    with ThreadPoolExecutor(workers) as ex, open(DETAILS, "a", encoding="utf-8") as f:
        for k, (batch, got) in enumerate(zip(batches, ex.map(details_batch, batches)), 1):
            row = {n.lower(): got.get(n.lower()) for n in batch}
            f.write(json.dumps(row) + "\n")
            f.flush()
            cache.update(row)
            if k % 50 == 0:
                print(f"details: {k}/{len(batches)} queries")
    return {n.lower(): cache[n.lower()] for n in names if cache.get(n.lower())}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--min-stars", type=int, default=1)
    ap.add_argument("--limit", type=int, default=3000)
    ap.add_argument("--max-mb", type=int, default=200, help="skip larger repositories (GitHub size)")
    ap.add_argument("--finish", action="store_true",
                    help="write corpus_code.json from the ranges finished so far, searching nothing "
                         "(safe while a search runs; rerun it later to take in the rest)")
    a = ap.parse_args()
    done = {}
    if PROGRESS.exists():
        for line in PROGRESS.read_text(encoding="utf-8").splitlines():
            try:
                row = json.loads(line)
            except json.JSONDecodeError:  # a line a running search is still writing
                continue
            done[row["query"]] = row["repos"]
    found = set()
    if a.finish:
        for repos in done.values():
            found.update(repos)
    else:
        for q in QUERIES:
            search(q, 0, MAX_SIZE, found, done)
            search(q, MAX_SIZE + 1, None, found, done)
    have = set()
    for f in DATA.glob("corpus_*.json"):
        if f.name != "corpus_code.json":
            have |= {r["repo"].lower() for r in json.loads(f.read_text(encoding="utf-8"))["repos"]}
    meta = details({n for n in found if n.lower() not in have})
    new = [v for v in meta.values() if not v["isFork"] and not v["isArchived"]
           and v["stargazerCount"] >= a.min_stars and v["diskUsage"] <= a.max_mb * 1024
           and v["defaultBranchRef"]]
    new.sort(key=lambda v: -v["stargazerCount"])
    rows = [{"name": v["nameWithOwner"].split("/")[1], "repo": v["nameWithOwner"],
             "branch": v["defaultBranchRef"]["name"], "status": "code-search",
             "stars": v["stargazerCount"], "size_kb": v["diskUsage"],
             "license": (v["licenseInfo"] or {}).get("spdxId") or "none", "distro": "github",
             "packs": "jazzy"} for v in new[: a.limit]]
    rows.sort(key=lambda r: r["repo"].lower())
    out = DATA / "corpus_code.json"
    out.write_text(json.dumps({"distro": "code", "source": "GitHub code search: " + "; ".join(QUERIES),
                               "searched": time.strftime("%Y-%m-%d"), "found": len(found),
                               "not_in_corpora": len(meta), "repos": rows}, indent=1),
                   encoding="utf-8")
    print(f"{len(found)} found, {len(meta)} not in other corpora, {len(rows)} -> {out}")


if __name__ == "__main__":
    main()
