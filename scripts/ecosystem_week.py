"""Weekly ecosystem snapshot: summarise a field run into the files the website shows.

Reads research/data/s2_results_<distro>.jsonl (written by research/s2_field/field.py) and
writes, into OUT (default: ecosystem/):

- latest.json: this week's run: repositories analysed, with findings, per rule (findings and
  repositories), per severity, failures, and median analysis time;
- trend.json: one small row per run, appended to the existing file (the history the page draws).

Only aggregate counts are published; no file contents. Usage:
    python scripts/ecosystem_week.py --distro jazzy --version 0.3.0 [--out ecosystem]
"""

import argparse
import collections
import datetime
import json
import statistics
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def summarise(rows, distro, version, date):
    ok = [r for r in rows if not r.get("error")]
    by_rule = collections.Counter()
    repos_by_rule = collections.defaultdict(set)
    by_sev = collections.Counter()
    for r in ok:
        for f in r.get("findings", []):
            by_rule[f["rule"]] += 1
            repos_by_rule[f["rule"]].add(r["repo"])
            by_sev[f.get("severity", "warning")] += 1
    secs = [r["secs"] for r in ok if isinstance(r.get("secs"), (int, float))]
    return {
        "date": date,
        "distro": distro,
        "rosfix": version,
        "repos": len(rows),
        "analysed": len(ok),
        "failed": len(rows) - len(ok),
        "with_findings": sum(1 for r in ok if r.get("findings")),
        "findings": sum(by_rule.values()),
        "severity": {k: by_sev.get(k, 0) for k in ("error", "warning", "info")},
        "rules": {
            k: {"findings": by_rule[k], "repos": len(repos_by_rule[k])}
            for k in sorted(by_rule, key=lambda k: (-by_rule[k], k))
        },
        "median_secs": round(statistics.median(secs), 3) if secs else None,
    }


def trend_row(s):
    top = list(s["rules"])[:5]
    return {k: s[k] for k in ("date", "distro", "rosfix", "analysed", "with_findings", "findings")} | {
        "severity": s["severity"],
        "top_rules": top,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--distro", default="jazzy")
    ap.add_argument("--version", required=True)
    ap.add_argument("--out", default=str(ROOT / "ecosystem"))
    ap.add_argument("--results", help="results file [default: research/data/s2_results_<distro>.jsonl]")
    ap.add_argument("--date", default=datetime.date.today().isoformat())
    a = ap.parse_args()
    src = Path(a.results or ROOT / "research" / "data" / f"s2_results_{a.distro}.jsonl")
    rows = [json.loads(l) for l in src.read_text(encoding="utf-8").splitlines() if l.strip()]
    if not rows:
        sys.exit(f"no results in {src}")
    s = summarise(rows, a.distro, a.version, a.date)
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    (out / "latest.json").write_text(json.dumps(s, indent=1) + "\n", encoding="utf-8")
    trend_file = out / "trend.json"
    trend = json.loads(trend_file.read_text(encoding="utf-8")) if trend_file.exists() else []
    # One row per date and distro: a re-run on the same day replaces it.
    trend = [t for t in trend if (t["date"], t["distro"]) != (s["date"], s["distro"])]
    trend.append(trend_row(s))
    trend.sort(key=lambda t: (t["date"], t["distro"]))
    trend_file.write_text(json.dumps(trend, indent=1) + "\n", encoding="utf-8")
    print(f"{s['analysed']} repositories, {s['with_findings']} with findings, "
          f"{s['findings']} findings -> {out}", file=sys.stderr)


if __name__ == "__main__":
    main()
