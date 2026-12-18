"""Index three published sets of real ROS bugs and misconfigurations as frozen evaluation data.

Nothing here is trained on: the sets exist to test a ranker on mistakes it has never seen, and
their repositories must stay out of every training fold.

  ROBUST (Timperley et al., EMSE 2024): 221 bugs from 7 ROS systems, each a YAML `.bug` file
    with the issue, the fixing pull request, the fixed files and commits.
    github.com/robust-rosin/robust
  ISSTA'24 misconfigurations (Canelas et al.): ROS Answers questions mapped to a taxonomy of
    misconfigurations; the mapping is a table in study-dataset.pdf, the questions are JSON.
    Zenodo record 12643079 (CC-BY-4.0)
  ROSDiscover evaluation (Timperley et al., ICSA 2022): architecture misconfiguration bugs.
    github.com/cmu-rss-lab/rosdiscover-evaluation (MIT)

The sets are fetched by hand into research/.cache/eval/{robust/repo, issta24/x, rosdiscover/repo}.

Usage: python research/s15_eval/index.py
Writes research/data/eval/{robust.jsonl, issta24.jsonl, rosdiscover.jsonl, stats.txt}.
"""

import csv
import json
import os
import re
from collections import Counter
from pathlib import Path

import pypdf
import yaml

ROOT = Path(__file__).resolve().parents[2]
EVAL = ROOT / "research" / ".cache" / "eval"
OUT = ROOT / "research" / "data" / "eval"

# Files rosfix reads: a fix touching one of these is a configuration repair rosfix could see.
CONFIG = re.compile(r"(\.launch(\.py|\.xml|\.ya?ml)?|\.ya?ml|\.urdf|\.xacro|\.srdf|\.sdf|"
                    r"package\.xml|CMakeLists\.txt|setup\.py|setup\.cfg|\.rviz)$", re.I)


def robust():
    rows = []
    for f in sorted((EVAL / "robust" / "repo").rglob("*.bug")):
        b = yaml.safe_load(f.read_text(encoding="utf-8"))
        bug, fix = b.get("bug") or {}, b.get("fix") or {}
        files = fix.get("fix-in") or []
        # A commit is {repo, hash, stats} or, in older bug files, the bare hash.
        commits = [{"repo": c.get("repo"), "hash": c.get("hash")} if isinstance(c, dict)
                   else {"repo": fix.get("repo"), "hash": str(c)}
                   for c in fix.get("commits") or []]
        rows.append({
            "id": f"robust/{b.get('system') or f.parent.parent.name}/{f.stem}",
            "system": b.get("system"),
            "title": b.get("title"),
            "classification": b.get("classification"),
            "severity": b.get("severity"),
            "phase": bug.get("phase"),
            "package": bug.get("package"),
            "issue": bug.get("issue"),
            "reported": str(bug.get("time-reported") or ""),
            "pull_request": fix.get("pull-request"),
            "fix_files": files,
            "fix_languages": fix.get("languages") or [],
            "config_fix": any(CONFIG.search(x) for x in files),
            "commits": commits,
            # Every ROBUST system is a ROS 1 code base (2012-2019); kept to say so in reports.
            "ros": 1,
        })
    return rows


def issta():
    base = EVAL / "issta24" / "x" / "artifact-study-misconfigurations" / "empirical-study"
    text = "\n".join(p.extract_text() for p in pypdf.PdfReader(base / "study-dataset.pdf").pages)
    cats, cur = {}, None
    for tok in re.split(r"\s+", text):
        m = re.fullmatch(r"([A-Z][A-Z_]+:[A-Za-z][\w-]*)", tok)
        if m:
            cur = m.group(1)
            continue
        q = re.search(r"answers\.ros\.org/question/(\d+)", tok)
        if q and cur:
            cats.setdefault(int(q.group(1)), set()).add(cur)
    # The question snapshot: question<N>.json, N an index; the id is in the url.
    by_id = {}
    for e in os.scandir(base / "study-data"):
        if not e.name.endswith(".json"):
            continue
        with open(e.path, encoding="utf-8") as fh:
            head = fh.read(400)
        m = re.search(r"answers\.ros\.org/question/(\d+)", head)
        if m and int(m.group(1)) in cats:
            by_id[int(m.group(1))] = e.path
    rows = []
    for qid in sorted(cats):
        q = {}
        if qid in by_id:
            q = json.loads(Path(by_id[qid]).read_text(encoding="utf-8"))
        rows.append({
            "id": f"issta24/{qid}",
            "url": f"https://answers.ros.org/question/{qid}",
            "categories": sorted(cats[qid]),
            "title": q.get("title"),
            "date": q.get("date"),
            "content_html": q.get("content"),
            "has_snapshot": qid in by_id,
        })
    return rows


def rosdiscover():
    """The topic-misconfiguration bugs of results/data/RosTopicBugs - Bug Data Set.csv: commits
    before, introducing and fixing each bug, and the launch files involved."""
    repo = EVAL / "rosdiscover" / "repo"
    path = repo / "results" / "data" / "RosTopicBugs - Bug Data Set.csv"
    rows = []
    with open(path, encoding="utf-8", newline="") as f:
        for b in csv.DictReader(f):
            if not (b.get("Bug ID") or "").strip():
                continue
            launch = [x.strip() for x in re.split(r"\s+and\s+", b.get("Launch File(s)") or "")
                      if x.strip() and x.strip() != "-"]
            rows.append({
                "id": f"rosdiscover/{b['Bug ID'].strip()}",
                "description": b.get("Bug Description"),
                "rule": b.get("Rule"),
                "in_evaluation": (b.get("In ROSDiscover Evaluation Data Set") or "").strip() == "Yes",
                "repo": b.get("GH Repo"),
                "pre_bug": (b.get("Pre-Bug Commit ID") or "").strip(),
                "bug_commit": (b.get("Bug Commit ID") or "").strip(),
                "fix_commit": (b.get("Bug-Fix Commit ID") or "").strip(),
                "launch_files": launch,
                "distro": (b.get("ROS Version") or "").strip(),
                "topics": b.get("Topic(s)"),
                "ros": 1,
            })
    return rows


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    sets = {"robust": robust(), "issta24": issta(), "rosdiscover": rosdiscover()}
    lines = []
    for name, rows in sets.items():
        with open(OUT / f"{name}.jsonl", "w", encoding="utf-8") as f:
            for r in rows:
                f.write(json.dumps(r, default=str) + "\n")
        lines.append(f"{name}: {len(rows)} entries")
    r = sets["robust"]
    lines.append(f"robust: {sum(x['config_fix'] for x in r)} fixes touch a file rosfix reads; "
                 f"classes {Counter(x['classification'] for x in r).most_common(8)}")
    i = sets["issta24"]
    lines.append(f"issta24: {sum(x['has_snapshot'] for x in i)} with the question text; "
                 f"top categories {Counter(c.split(':')[0] for x in i for c in x['categories']).most_common()}")
    (OUT / "stats.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print("\n".join(lines))


if __name__ == "__main__":
    main()
