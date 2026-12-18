"""What ros2_controllers parameter specs would add to the packs.

1. Reads every generate_parameter_library spec of ros2_controllers (Jazzy branch, src/ only)
   and flattens it to parameter names (`__map_<x>` segments become `*`).
2. Scans the field-study corpus for controller sections whose `type` is an upstream
   controller (`<pkg>/<Class>`), skipping repositories that vendor that controller's source.
3. Reports keys that the controller's spec does not declare, with the closest declared name.

These are parameters the controller ignores silently today, and that rosfix cannot report
when the controller is installed from binaries, because the packs carry no controller specs.

Usage: research/.cache/venv-r2i/Scripts/python -I research/packs/controllers.py
"""

import difflib
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[2]
SPECS = ROOT / ".packs-src" / "jazzy" / "ros2_controllers"
OLD = ROOT / ".packs-src" / "humble" / "ros2_controllers"
# Declared for every controller by controller_interface (ControllerInterfaceBase::init and the
# controller manager), not by the controller's own spec.
BASE = {"type", "update_rate", "is_async", "thread_priority", "use_sim_time", "params_file",
        "fallback_controllers", "qos_overrides"}
HEAD = ROOT / "research" / ".cache" / "head"


def flatten(d, prefix=""):
    out = set()
    for k, v in (d or {}).items():
        seg = "*" if str(k).startswith("__map_") else str(k)
        name = f"{prefix}{seg}"
        if isinstance(v, dict) and "type" in v and not isinstance(v["type"], dict):
            out.add(name)
        elif isinstance(v, dict):
            out |= flatten(v, name + ".")
    return out


def load_specs(root=SPECS):
    specs = {}
    for f in root.rglob("*.yaml"):
        rel = f.relative_to(root).parts
        if "src" not in rel or "test" in rel:
            continue
        try:
            doc = yaml.safe_load(f.read_text("utf-8"))
        except Exception:
            continue
        if not isinstance(doc, dict) or len(doc) != 1:
            continue
        (_, body), = doc.items()
        names = flatten(body)
        if names:
            specs.setdefault(rel[0], set()).update(names)
    return specs


def matches(key, names):
    for n in names:
        if "*" not in n:
            if n == key:
                return True
        elif re.fullmatch(re.escape(n).replace(r"\*", r"[^.]+"), key):
            return True
    # nested maps declared as a whole (e.g. `gains` under a map) accept deeper keys
    return any(key.startswith(n + ".") for n in names if "*" not in n)


def flat_values(d, prefix=""):
    for k, v in (d or {}).items():
        name = f"{prefix}{k}"
        if isinstance(v, dict):
            yield from flat_values(v, name + ".")
        else:
            yield name


def main():
    specs = load_specs()
    old = load_specs(OLD)
    print(f"# Controller parameters the packs do not carry\n")
    print(f"{len(specs)} ros2_controllers packages with generate_parameter_library specs, "
          f"{sum(len(v) for v in specs.values())} declared parameter names (Jazzy).\n")
    sections = Counter()
    keys_checked = 0
    unknown = []
    repos = set()
    for repo in sorted(p for p in HEAD.iterdir() if p.is_dir()):
        vendored = {p.name for p in repo.rglob("*") if p.is_dir() and p.name in specs}
        for f in repo.rglob("*.yaml"):
            if ".git" in f.parts or "test" in f.parts or f.stat().st_size > 512 * 1024:
                continue
            t = f.read_text("utf-8", "replace")
            if "ros__parameters" not in t or "type:" not in t:
                continue
            try:
                docs = list(yaml.safe_load_all(t))
            except Exception:
                continue
            for doc in docs:
                if not isinstance(doc, dict):
                    continue
                cm = doc.get("controller_manager", {}) or {}
                cmp = (cm.get("ros__parameters", {}) or {}) if isinstance(cm, dict) else {}
                types = {}
                for name, v in cmp.items():
                    if isinstance(v, dict) and isinstance(v.get("type"), str):
                        types[name] = v["type"]
                for name, ty in types.items():
                    pkg = ty.split("/")[0]
                    if pkg not in specs or pkg in vendored:
                        continue
                    sec = doc.get(name, {})
                    params = (sec.get("ros__parameters") if isinstance(sec, dict) else None) or {}
                    if not isinstance(params, dict):
                        continue
                    sections[pkg] += 1
                    repos.add(repo.name)
                    for key in flat_values(params):
                        if key.split(".")[0] in BASE:
                            continue
                        keys_checked += 1
                        if not matches(key, specs[pkg]):
                            close = difflib.get_close_matches(key, sorted(specs[pkg]), n=1, cutoff=0.75)
                            was = "Humble only" if matches(key, old.get(pkg, set())) else ""
                            unknown.append((repo.name.replace("__", "/"), str(f.relative_to(repo)), pkg, key,
                                            close[0] if close else "", was))
    print(f"Corpus: {sum(sections.values())} controller sections of upstream controllers in "
          f"{len(repos)} repositories; {keys_checked} keys checked; {len(unknown)} keys not declared "
          f"by the controller ({sum(1 for u in unknown if u[4])} with a close declared name).\n")
    print("Sections per controller: " + ", ".join(f"`{k}` {v}" for k, v in sections.most_common()) + "\n")
    pairs = Counter((u[2], u[3], u[5]) for u in unknown)
    rp = defaultdict(set)
    for u in unknown:
        rp[(u[2], u[3], u[5])].add(u[0])
    print(f"{len(pairs)} distinct (controller, key) pairs; {sum(1 for u in unknown if u[5])} keys exist only "
          f"in the Humble spec (removed or renamed since).\n")
    print("| controller | key | occurrences | repositories | note |\n|---|---|---:|---:|---|")
    for (c, k, was), n in pairs.most_common():
        print(f"| `{c}` | `{k}` | {n} | {len(rp[(c, k, was)])} | {was} |")
    print("\n## All occurrences\n")
    print("| repository | file | controller | key | closest declared | note |\n|---|---|---|---|---|---|")
    for u in sorted(unknown):
        print(f"| {u[0]} | `{u[1]}` | `{u[2]}` | `{u[3]}` | {('`' + u[4] + '`') if u[4] else ''} | {u[5]} |")


if __name__ == "__main__":
    main()
