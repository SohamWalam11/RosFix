#!/usr/bin/env python3
"""Writes site/public/data/releases.json: every published rosfix version, oldest to newest.

A version is listed when it is on crates.io or has a published (non-draft) GitHub release.
For each version it records the date, the minimum Rust version, PyPI files, GitHub release
assets (binaries with SHA-256 digests), the Docker tags and, when the git tag exists
locally, the rule and agent counts from that tag's README and a changelog.

Needs network access to crates.io, PyPI and the GitHub API, and the git tags (in CI:
actions/checkout with fetch-depth: 0). Set GITHUB_TOKEN to avoid the API rate limit.

    python3 scripts/site_releases.py [OUT]
"""

import json
import os
import re
import subprocess
import sys
import urllib.request

REPO = "SohamWalam11/RosFix"
CRATE = "rosfix"
IMAGE = "ghcr.io/sohamwalam11/rosfix"
DISTROS = ["humble", "jazzy", "kilted"]
UA = {"User-Agent": "rosfix-site-build (https://github.com/%s)" % REPO}


def get_json(url, headers=None):
    req = urllib.request.Request(url, headers={**UA, **(headers or {})})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.load(r)


def key(v):
    return tuple(int(x) for x in re.findall(r"\d+", v)[:3])


def git(*args):
    try:
        return subprocess.run(["git", *args], capture_output=True, text=True, check=True).stdout
    except (subprocess.CalledProcessError, FileNotFoundError):
        return None


def tag_facts(tag, prev_tag):
    readme = git("show", f"{tag}:README.md")
    if readme is None:
        return {}
    facts = {}
    # Count the rule registry itself: READMEs at some tags carry an older count.
    registry = git("show", f"{tag}:crates/ros2-safety-lint/src/rules.rs") or ""
    rules = re.findall(r'rule!\(\s*"([A-Z]\d{3})",\s*"[^"]*",\s*"(\w+)"', registry)
    m = re.search(r"(\d+) rules in (\d+) agents", readme)
    if rules:
        facts["rules"] = len({r for r, _ in rules})
        facts["agents"] = len({a for _, a in rules})
    elif m:
        facts["rules"], facts["agents"] = int(m.group(1)), int(m.group(2))
    cargo = git("show", f"{tag}:crates/ros2-safety-lint/Cargo.toml") or ""
    m = re.search(r'rust-version\s*=\s*"([^"]+)"', cargo)
    if m:
        facts["msrv"] = m.group(1)
    rng = f"{prev_tag}..{tag}" if prev_tag else tag
    log = git("log", "--no-merges", "--format=%s", rng) or ""
    changes = [
        s for s in log.splitlines()
        if re.match(r"^(feat|fix|perf|docs)(\(.+\))?!?:", s) and "chore(release)" not in s
    ]
    if changes:
        facts["changes"] = changes[:25]
    return facts


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "site/public/data/releases.json"
    gh_headers = {"Accept": "application/vnd.github+json"}
    if os.environ.get("GITHUB_TOKEN"):
        gh_headers["Authorization"] = "Bearer " + os.environ["GITHUB_TOKEN"]

    crates = {
        v["num"]: v
        for v in get_json(f"https://crates.io/api/v1/crates/{CRATE}/versions")["versions"]
    }
    try:
        pypi = get_json(f"https://pypi.org/pypi/{CRATE}/json")["releases"]
    except Exception:
        pypi = {}
    gh = {}
    for r in get_json(f"https://api.github.com/repos/{REPO}/releases?per_page=100", gh_headers):
        if r.get("draft"):
            continue
        gh[r["tag_name"].lstrip("v")] = r

    versions = sorted(set(crates) | set(gh), key=key)
    tags = set((git("tag", "--list", "v*") or "").split())
    listed = []
    prev_tag = None
    for v in versions:
        c = crates.get(v, {})
        r = gh.get(v)
        tag = f"v{v}"
        entry = {
            "version": v,
            "date": (c.get("created_at") or (r or {}).get("published_at") or "")[:10],
            "yanked": bool(c.get("yanked")),
            "msrv": c.get("rust_version"),
            "crates_io": bool(c),
            "pypi": [
                {"file": f["filename"], "size": f["size"], "kind": f["packagetype"]}
                for f in pypi.get(v, [])
            ],
            "github": None,
            "docker": [],
        }
        if r:
            entry["github"] = {
                "url": r["html_url"],
                "notes": (r.get("body") or "").strip(),
                "assets": [
                    {
                        "name": a["name"],
                        "size": a["size"],
                        "url": a["browser_download_url"],
                        "sha256": (a.get("digest") or "").removeprefix("sha256:") or None,
                    }
                    for a in r.get("assets", [])
                ],
            }
            if key(v) >= (0, 2, 3):
                entry["docker"] = [f"{IMAGE}:v{v}-{d}-lite" for d in DISTROS]
        if tag in tags:
            facts = tag_facts(tag, prev_tag)
            entry.update({k: val for k, val in facts.items() if k != "msrv" or not entry["msrv"]})
            prev_tag = tag
        listed.append(entry)

    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    with open(out, "w", encoding="utf-8") as f:
        json.dump({"repo": REPO, "versions": listed}, f, indent=1)
    print(f"site_releases: {len(listed)} versions -> {out}", file=sys.stderr)


if __name__ == "__main__":
    main()
