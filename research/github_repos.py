"""Add GitHub repositories with ROS 2 topics that rosdistro does not list.

Usage: python research/github_repos.py [--min-stars 5] [--limit 600] [--topics ros2,nav2]
Needs the GitHub CLI (`gh`, logged in): the search API answers at most 1,000 results per
query, so each topic's search is split into star ranges. Repositories already in any
data/corpus_<distro>.json, forks, archived repositories and ones over
`--max-mb` (GitHub's size, default 200 MB) are left out. The most-starred
`--limit` are written to data/corpus_github.json in the corpus format, with the default
branch, the SPDX license GitHub reports, and the jazzy knowledge packs (the newest LTS;
these repositories name no distro).
"""

import argparse
import json
import subprocess
import time

from common import DATA

# Star ranges small enough that each query stays under the 1,000-result cap.
RANGES = ["5..6", "7..8", "9..10", "11..13", "14..16", "17..20", "21..25", "26..32", "33..42",
          "43..55", "56..75", "76..100", "101..150", "151..250", "251..500", ">500"]


def search(topic, stars):
    rows, page = [], 1
    while page <= 10:  # 10 pages of 100 = the API's 1,000-result cap
        q = f"topic:{topic} stars:{stars} fork:false archived:false"
        r = subprocess.run(["gh", "api", "-X", "GET", "search/repositories", "-f", f"q={q}",
                            "-f", "per_page=100", "-f", f"page={page}", "-f", "sort=stars"],
                           capture_output=True, text=True, encoding="utf-8")
        if r.returncode:
            if "rate limit" in r.stderr.lower():
                time.sleep(60)
                continue
            raise SystemExit(f"gh api failed for topic:{topic} stars:{stars}: {r.stderr.strip()}")
        data = json.loads(r.stdout)
        rows += data["items"]
        if len(data["items"]) < 100:
            break
        page += 1
        time.sleep(2.5)  # search API: 30 requests a minute
    return rows


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--min-stars", type=int, default=5)
    ap.add_argument("--limit", type=int, default=600)
    ap.add_argument("--topics", default="ros2", help="comma-separated GitHub topics")
    ap.add_argument("--max-mb", type=int, default=200, help="skip larger repositories (GitHub size)")
    a = ap.parse_args()
    have = set()
    for f in DATA.glob("corpus_*.json"):
        if f.name != "corpus_github.json":
            have |= {r["repo"].lower() for r in json.loads(f.read_text(encoding="utf-8"))["repos"]}
    found = {}
    topics = [t.strip() for t in a.topics.split(",") if t.strip()]
    for topic in topics:
        for stars in RANGES:
            if ".." in stars and int(stars.split("..")[1]) < a.min_stars:
                continue
            items = search(topic, stars)
            print(f"topic:{topic} stars {stars}: {len(items)}")
            for it in items:
                if it["stargazers_count"] >= a.min_stars:
                    found[it["full_name"].lower()] = it
    new = [it for k, it in found.items() if k not in have and it["size"] <= a.max_mb * 1024]
    new.sort(key=lambda it: -it["stargazers_count"])
    rows = [{"name": it["name"], "repo": it["full_name"], "branch": it["default_branch"],
             "status": "github", "stars": it["stargazers_count"], "size_kb": it["size"],
             "license": (it.get("license") or {}).get("spdx_id") or "none", "distro": "github",
             "packs": "jazzy"} for it in new[: a.limit]]
    rows.sort(key=lambda r: r["repo"].lower())
    out = DATA / "corpus_github.json"
    out.write_text(json.dumps({"distro": "github", "source": "GitHub search " + " ".join(f"topic:{t}" for t in topics),
                               "searched": time.strftime("%Y-%m-%d"), "found": len(found),
                               "not_in_rosdistro": len(new), "repos": rows}, indent=1),
                   encoding="utf-8")
    print(f"{len(found)} found, {len(new)} not in rosdistro corpora, {len(rows)} -> {out}")


if __name__ == "__main__":
    main()
