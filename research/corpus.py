"""Build the study corpus: every GitHub source repository indexed in a rosdistro distribution.

Usage: python research/corpus.py [--distro jazzy]
Writes research/data/corpus_<distro>.json: [{"name", "repo", "branch", "status"}], sorted.
The rosdistro commit used is recorded so the corpus is reproducible.

       python research/corpus.py --extra humble,kilted,rolling,iron
Builds those distributions' corpora, then research/data/corpus_extra.json: the repositories
not in corpus_jazzy.json, each once (first distribution listed wins), with the branch that
distribution builds and "packs": the knowledge packs to check it with (the distribution, or
the nearest bundled one for distributions rosfix has no packs for).
"""

import argparse
import json
import urllib.request

import yaml

from common import DATA, run, slug

# No API, no token: the commit comes from `git ls-remote`, the file from a public raw URL.
RAW = "https://raw.githubusercontent.com/ros/rosdistro/{sha}/{distro}/distribution.yaml"


def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "rosfix-research"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


def rosdistro_head():
    out = run(["git", "ls-remote", "https://github.com/ros/rosdistro.git", "refs/heads/master"]).stdout
    return out.split()[0]


# Distributions without bundled knowledge packs are checked with the nearest that has them.
PACKS = {"humble": "humble", "iron": "jazzy", "jazzy": "jazzy", "kilted": "kilted", "rolling": "kilted"}


def build(distro, sha):
    dist = yaml.safe_load(get(RAW.format(sha=sha, distro=distro)))
    rows, seen = [], set()
    for name, entry in dist["repositories"].items():
        src = entry.get("source") or {}
        full = slug(src.get("url", "")) if "github.com" in src.get("url", "") else None
        if not full or full.lower() in seen:
            continue
        seen.add(full.lower())
        rows.append({"name": name, "repo": full, "branch": src.get("version"),
                     "status": entry.get("status", "unknown")})
    rows.sort(key=lambda r: r["repo"].lower())
    write(distro, sha, rows)
    return rows


def write(distro, sha, rows):
    DATA.mkdir(exist_ok=True)
    out = DATA / f"corpus_{distro}.json"
    out.write_text(json.dumps({"distro": distro, "rosdistro_commit": sha, "repos": rows},
                              indent=1), encoding="utf-8")
    print(f"{len(rows)} repositories -> {out}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--distro", default="jazzy")
    ap.add_argument("--extra", help="comma-separated distributions to add beyond corpus_jazzy.json")
    a = ap.parse_args()
    sha = rosdistro_head()
    if not a.extra:
        build(a.distro, sha)
        return
    base = json.loads((DATA / "corpus_jazzy.json").read_text(encoding="utf-8"))["repos"]
    seen = {r["repo"].lower() for r in base}
    extra = []
    for distro in a.extra.split(","):
        for r in build(distro, sha):
            if r["repo"].lower() not in seen:
                seen.add(r["repo"].lower())
                extra.append({**r, "distro": distro, "packs": PACKS[distro]})
    extra.sort(key=lambda r: r["repo"].lower())
    write("extra", sha, extra)


if __name__ == "__main__":
    main()
