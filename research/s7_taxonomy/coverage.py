"""Coverage of the ISSTA 2024 misconfiguration taxonomy by rosfix rules.

The taxonomy is Canelas et al., "Understanding Misconfigurations in ROS" (ISSTA 2024,
Fig. 3), as used for labelling in research/s1_mined/LABELING.md. Each sub-category gets a
verdict and the rules that detect it:

- covered:    rules detect the usual form of the mistake from the workspace files;
- partial:    rules detect some forms; the note says which are missed;
- gap:        detectable from the files in principle, but no rule does it yet;
- not static: needs the running robot or the physical world (tuning, calibration,
              timing, sensors), so no file-only checker can find it.

Every rule ID is checked against rules.rs, and each row carries the number of genuine
fixes of that sub-category among Study 1's hand-labelled commits (labels_*.json), so the
table shows where real mistakes fall, not only how many boxes are ticked.

    python research/s7_taxonomy/coverage.py crates/ros2-safety-lint/src/rules.rs \
        research/data/s1_labels research/data/s7_coverage
"""

import collections
import glob
import json
import os
import re
import sys

# (category, sub-category, verdict, rules, note)
MAP = [
    ("Messages", "Format", "partial", "T003 G001 I001 I002", "type disagreements between endpoints and invalid interface files; not wrong field contents"),
    ("Messages", "No Publisher", "covered", "T005 T001", ""),
    ("Messages", "Conflicting Publishers", "gap", "", "two publishers on a topic that expects one (F006 covers the TF case)"),
    ("Messages", "Filters", "not static", "", ""),
    ("Messages", "Periodic", "partial", "K006", "only a zero-period timer"),
    ("Messages", "Frequency", "partial", "C010", "only controller update rates"),
    ("Messages", "Stale Data", "not static", "", ""),
    ("Messages", "Synchronization", "covered", "Q001 Q002 Q003 Q004 Q005 Q006", "QoS incompatibilities"),
    ("Launch", "Includes", "covered", "L005 A001 R001", ""),
    ("Launch", "Duplication", "covered", "A003", ""),
    ("Launch", "Race Conditions", "partial", "M001 M002 A005", "lifecycle bring-up and container targets; not general start-up order"),
    ("Launch", "Arguments", "covered", "A001 A002 A004 A006 A007", ""),
    ("Launch", "Environment variables", "covered", "D001 D002 D003 D004 D005 X006", ""),
    ("Parameters", "Missing", "covered", "P005 P009", ""),
    ("Parameters", "Default", "partial", "P005", "a missing default; not a default that is wrong for the robot"),
    ("Parameters", "Dead Writes", "covered", "P001 P002 P003 P007 Q005 G004 V001 V002", ""),
    ("Parameters", "Incorrect", "covered", "P004 P006 C009 V003 H001 H003 N004", "types, declared ranges and validators; not values that are valid but wrong"),
    ("Parameters", "Dependency", "partial", "P008 N005 C004", "known contradictions only"),
    ("Semantic Types", "Constraints", "partial", "P006 C009", "declared constraints only"),
    ("Semantic Types", "Color Format", "not static", "", ""),
    ("Semantic Types", "Pointcloud Transformations", "not static", "", ""),
    ("Semantic Types", "Image Transformations", "not static", "", ""),
    ("Semantic Types", "Physical Units", "partial", "U002 U004", "physically impossible inertia and empty joint limits"),
    ("Names", "Mismatches", "covered", "T001 T002 T005 T006 F004 N003 C001 C005 V004 H002", ""),
    ("Names", "Namespaces", "covered", "T004 F003", ""),
    ("Names", "Remapping", "covered", "T002", ""),
    ("Nodes", "Missing", "covered", "L001 M002 A005", ""),
    ("Nodes", "Incorrect", "covered", "L001 L003 L006 L010 C003 N002 N008 N009 U006", "wrong executable, plugin or component names"),
    ("Nodes", "Nodelet manager", "covered", "A005 L006 L010", "ROS 2 component containers"),
    ("Timeliness", "Simulation time", "covered", "S001 S002 S003 S004 S005", ""),
    ("Timeliness", "Timing assumptions", "partial", "E001 E002 E004 F008", "executor deadlocks and blocking callbacks; not timing between machines"),
    ("TF", "Incorrect Transform", "partial", "F002 F003 F005", "malformed or cyclic static transforms; not wrong offsets"),
    ("TF", "Missing Transform", "partial", "F004 N003 H002", "frames named in parameters; transforms broadcast at runtime need a broadcaster catalog"),
    ("TF", "Duplication of transforms", "covered", "F001 F006", ""),
    ("Embedded DSL", "Navigation Stack", "covered", "N001 N002 N003 N004 N005 N006 N008 N009 N010 N011", ""),
    ("Embedded DSL", "URDF", "covered", "U001 U002 U003 U004 U005 U006", ""),
    ("Embedded DSL", "MoveIt!", "covered", "V001 V002 V003 V004 V005 V006", ""),
    ("Embedded DSL", "ROS Control", "covered", "C001 C002 C003 C004 C005 C006 C007 C008 C009 C010 C011 C012 C013", ""),
    ("Embedded DSL", "Robot Localization", "covered", "H001 F006", ""),
    ("Calibration", "Cameras", "partial", "L013", "only a camera_info_url that cannot be loaded"),
    ("Calibration", "Odometry", "not static", "", ""),
    ("Calibration", "PID controller parameters", "not static", "", ""),
    ("Contextual", "Simulation vs. Real", "not static", "", ""),
    ("Contextual", "Application-Environment", "not static", "", ""),
    ("Contextual", "Actuators", "not static", "", ""),
    ("Contextual", "Sensors", "not static", "", ""),
    ("Contextual", "Mechanical", "not static", "", ""),
    ("Contextual", "Compute", "not static", "", ""),
    ("Other Challenges", "Documentation", "not static", "", ""),
    ("Other Challenges", "BUG:Component", "partial", "K001 K002 K003 K004 K005 E003 F007 M003 P010", "known API misuse in node code"),
    ("Other Challenges", "BUG:Infrastructure", "not static", "", ""),
    ("Other Challenges", "Simulation", "partial", "G001 G002 G003 G004 G005 U005 U006", "ros_gz_bridge and simulator plugins"),
    # Study 1 labels outside the taxonomy's sub-categories (EXTRA): file-level mistakes.
    ("Launch", "Syntax", "partial", "R001", "a file that does not parse; not wrong code that parses"),
    ("Launch", "Malformed XML", "covered", "R001", ""),
    ("Launch", "Merge conflict markers", "covered", "R001", "the file does not parse"),
    ("Launch", "File path", "covered", "L005 L011", ""),
    # Not in the ISSTA taxonomy; Study 1 labels them as Packaging.
    ("Packaging", "Dependency", "covered", "L002 L009", ""),
    ("Packaging", "Install", "covered", "L003 L004 L010 L011", ""),
    ("Packaging", "Entry point", "covered", "L003 L012", ""),
    ("Packaging", "Build sources", "partial", "L007 L011", "interface and install sources; not CMake source lists"),
    ("Packaging", "Build config", "partial", "L008", "interface packages only"),
    ("Packaging", "ROS 1 leftovers", "covered", "O001 O002 O003", ""),
    ("Packaging", "Build condition", "gap", "", "planned: CMake and package.xml checks (0.3.3)"),
    ("Packaging", "Build flags", "gap", "", "planned: CMake and package.xml checks (0.3.3)"),
    ("Packaging", "CMake API", "gap", "", "planned: CMake and package.xml checks (0.3.3)"),
    ("Security", "SROS2", "covered", "X001 X002 X003 X004 X005 X006", "not in the taxonomy"),
]


EXTRA = {("Launch", "Syntax"), ("Launch", "Malformed XML"), ("Launch", "Merge conflict markers"),
         ("Launch", "File path")}


def rule_ids(rules_rs):
    text = open(rules_rs, encoding="utf-8").read()
    return set(re.findall(r'rule!\(\s*"([A-Z]\d{3})"', text))


def study1(labels_dir):
    c = collections.Counter()
    for f in sorted(glob.glob(os.path.join(labels_dir, "labels_*.json"))):
        for x in json.load(open(f, encoding="utf-8")):
            if isinstance(x, dict) and x.get("misconfig_fix") == "yes":
                c[(x.get("category"), x.get("subcategory"))] += 1
    return c


def main(rules_rs, labels_dir, out):
    known = rule_ids(rules_rs)
    used = set()
    for cat, sub, verdict, rules, _ in MAP:
        for r in rules.split():
            if r not in known:
                sys.exit(f"{cat}/{sub}: unknown rule {r}")
            used.add(r)
        if (verdict in ("covered", "partial")) != bool(rules.split()):
            sys.exit(f"{cat}/{sub}: verdict {verdict} with rules '{rules}'")
    fixes = study1(labels_dir)
    mapped = {(c, s) for c, s, *_ in MAP}

    rows = []
    for cat, sub, verdict, rules, note in MAP:
        rows.append({"category": cat, "subcategory": sub, "verdict": verdict,
                     "rules": rules.split(), "note": note, "study1_fixes": fixes.get((cat, sub), 0)})
    taxonomy = [r for r in rows if r["category"] not in ("Packaging", "Security")
                and (r["category"], r["subcategory"]) not in EXTRA]
    by = collections.Counter(r["verdict"] for r in taxonomy)
    weighted = collections.Counter()
    for r in rows:
        weighted[r["verdict"]] += r["study1_fixes"]
    unmapped = {k: v for k, v in fixes.items() if k not in mapped}

    md = ["# rosfix coverage of the ISSTA 2024 misconfiguration taxonomy", "",
          f"{len(known)} rules; {len(used)} of them are mapped below. "
          f"{len(taxonomy)} sub-categories of the taxonomy, as Study 1's labelling guide lists them "
          "(research/s1_mined/LABELING.md; it splits Timeliness into simulation time and other "
          "timing assumptions): " +
          ", ".join(f"{by[v]} {v}" for v in ("covered", "partial", "gap", "not static")) + ".", "",
          f"Study 1 has {sum(fixes.values())} hand-labelled genuine fixes. By the verdict of their "
          "sub-category: " + ", ".join(f"{weighted[v]} {v}" for v in ("covered", "partial", "gap", "not static")) +
          f", {sum(unmapped.values())} under labels outside this table.", "",
          "A covered sub-category means rules detect its usual file-level form, not that every "
          "instance is found: Study 1 measures recall on real fixes separately.", "",
          "| category | sub-category | verdict | rules | Study 1 fixes | not detected |",
          "|---|---|---|---|---:|---|"]
    for r in rows:
        md.append(f"| {r['category']} | {r['subcategory']} | {r['verdict']} | "
                  f"{' '.join(r['rules'])} | {r['study1_fixes']} | {r['note']} |")
    if unmapped:
        md += ["", "Study 1 labels outside the table: " +
               ", ".join(f"{c}/{s} ({n})" for (c, s), n in sorted(unmapped.items()))]
    os.makedirs(os.path.dirname(out) or ".", exist_ok=True)
    with open(out + ".md", "w", encoding="utf-8") as f:
        f.write("\n".join(md) + "\n")
    with open(out + ".json", "w", encoding="utf-8") as f:
        json.dump({"rules": len(known), "rules_mapped": sorted(used),
                   "rules_unmapped": sorted(known - used), "rows": rows,
                   "study1_unmapped": {f"{c}/{s}": n for (c, s), n in unmapped.items()}}, f, indent=1)
    print("\n".join(md[:7]))
    print("unmapped rules:", " ".join(sorted(known - used)) or "none")


if __name__ == "__main__":
    main(*sys.argv[1:4])
