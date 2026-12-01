"""ROSDiscover's detection benchmark, ported to ROS 2 and run with rosfix.

ROSDiscover (Timperley et al., ICSA 2022) evaluates on 30 architecture misconfiguration
bugs from five ROS 1 systems. rosfix reads ROS 2 workspaces only, so the bugs cannot be
analysed in their original form. What can be ported is what ROSDiscover itself checks: the
run-time architecture it recovered for the buggy and the fixed version of each subject
(nodes with their publishers, subscriptions, services and clients, by resolved name and
type). For each subject with both architectures, this script

1. writes a ROS 2 workspace per version: one package per original package, one C++ node
   per original node creating the same endpoints by their resolved names, and one launch
   file starting every node (one launch file, as the system ran as one graph);
2. runs `rosfix check --format json` on both;
3. takes as ground truth the names whose endpoints differ between the two architectures
   (a publisher, subscriber or type the fix added or removed), and counts the bug as
   detected when a buggy-version
   finding names one of them and the fixed version has no finding with the same rule and
   message.

ROSDiscover's own result per subject is read from its error-report.csv (a detection: the
buggy report names an error, the fixed one says NO RELEVANT ERROR DETECTED).

The port keeps names, types and connections; it loses what ROS 1 launch files, parameters
and nodelet loading did beyond that. Subjects whose architecture was not recovered are
reported as not portable.

    python research/s8_rosdiscover/port.py SUBJECTS_DIR ROSFIX_BIN OUT_DIR [--closed-world]

--closed-world turns on T005 (a subscription with no publisher anywhere), which is off by
default because a workspace is rarely the whole system.
"""

import csv
import json
import os
import re
import shutil
import subprocess
import sys

import yaml


def ident(s):
    return re.sub(r"[^A-Za-z0-9_]", "_", s).strip("_") or "x"


def norm(fmt):
    """`pkg/Type`, `pkg::Type` and `pkg/Type_` (the C++ struct) name the same type."""
    if not fmt or fmt == "any":
        return fmt
    pkg, _, name = fmt.replace("::", "/").partition("/")
    return f"{pkg}/{name.rstrip('_')}"


def cpp_type(fmt):
    pkg, _, name = (norm(fmt) or "std_msgs/String").partition("/")
    return f"{ident(pkg)}::msg::{ident(name.rstrip('_')) or 'String'}"


def srv_type(fmt):
    pkg, _, name = (norm(fmt) or "std_srvs/Empty").partition("/")
    return f"{ident(pkg)}::srv::{ident(name.rstrip('_')) or 'Empty'}"


def known_types(arch):
    """Name -> a concrete type some endpoint on it declares. ROSDiscover writes `any` when
    it cannot tell an endpoint's type; such an endpoint takes its counterpart's type, as
    ROSDiscover matches `any` with every type."""
    out = {}
    for n in arch:
        for k in ("pubs", "subs", "provides", "uses"):
            for e in n.get(k) or []:
                f = norm(e.get("format"))
                if f and f != "any" and "/" in f:
                    out.setdefault(e["name"], f)
    return out


def name_arg(name):
    """A recovered name as a C++ string literal; a name ROSDiscover could not recover
    (written as backslash-unknown) as a value only known at runtime, which rosfix treats
    as such."""
    if not name.startswith("/") and not re.fullmatch(r"[A-Za-z0-9_~/{}]+", name):
        return "this->get_name()"
    return f'"{name}"'


def roles(arch):
    """Name -> the endpoint kinds on it (pubs, subs, provides, uses) and their types."""
    out = {}
    for n in arch:
        for k in ("pubs", "subs", "provides", "uses"):
            for e in n.get(k) or []:
                out.setdefault(e["name"], set()).add((k, norm(e.get("format"))))
    return out


def truth_names(buggy, fixed):
    """Names whose endpoints the fix changed: a publisher, subscriber, server or client (or
    its type) added or removed. A subscription whose publisher the fix adds counts, though
    its own name is the same in both versions."""
    b, f = roles(buggy), roles(fixed)
    return sorted(n for n in set(b) | set(f) if b.get(n, set()) != f.get(n, set()))


def write_ws(arch, root, closed_world):
    if os.path.exists(root):
        shutil.rmtree(root)
    os.makedirs(root)
    if closed_world:
        # T005 (no publisher anywhere) is off by default: it assumes the workspace is the
        # whole system, which is ROSDiscover's assumption for these subjects.
        with open(os.path.join(root, "rosfix.toml"), "w", encoding="utf-8") as f:
            f.write('[rules]\nT005 = "warning"\n')
    types = known_types(arch)
    fmt = lambda e: types.get(e["name"]) if e.get("format") in (None, "any") else e.get("format")
    pkgs = {}
    for i, n in enumerate(arch):
        pkg = ident(n.get("package") or "unknown")
        exe = f"n{i}_{ident(os.path.splitext(n.get('kind') or 'node')[0])}"
        pkgs.setdefault(pkg, []).append((exe, n))
    launch = ["<launch>"]
    for pkg, nodes in sorted(pkgs.items()):
        d = os.path.join(root, pkg)
        os.makedirs(os.path.join(d, "src"), exist_ok=True)
        deps = set()
        for exe, n in nodes:
            body = []
            for k, call in (("pubs", "create_publisher"), ("subs", "create_subscription")):
                for j, e in enumerate(n.get(k) or []):
                    t = cpp_type(fmt(e))
                    deps.add(t.split("::")[0])
                    if k == "pubs":
                        body.append(f'    p{j}_ = {call}<{t}>({name_arg(e["name"])}, 10);')
                    else:
                        body.append(f'    s{j}_ = {call}<{t}>({name_arg(e["name"])}, 10, [](const {t}::SharedPtr) {{}});')
            for j, e in enumerate(n.get("provides") or []):
                t = srv_type(fmt(e))
                deps.add(t.split("::")[0])
                body.append(f'    v{j}_ = create_service<{t}>({name_arg(e["name"])}, [](const std::shared_ptr<{t}::Request>, std::shared_ptr<{t}::Response>) {{}});')
            for j, e in enumerate(n.get("uses") or []):
                t = srv_type(fmt(e))
                deps.add(t.split("::")[0])
                body.append(f'    c{j}_ = create_client<{t}>({name_arg(e["name"])});')
            members = "\n".join(
                [f"  rclcpp::PublisherBase::SharedPtr p{j}_;" for j in range(len(n.get("pubs") or []))]
                + [f"  rclcpp::SubscriptionBase::SharedPtr s{j}_;" for j in range(len(n.get("subs") or []))]
                + [f"  rclcpp::ServiceBase::SharedPtr v{j}_;" for j in range(len(n.get("provides") or []))]
                + [f"  rclcpp::ClientBase::SharedPtr c{j}_;" for j in range(len(n.get("uses") or []))]
            )
            node_name = ident(n.get("fullname") or n.get("name") or exe)
            src = (
                "#include <rclcpp/rclcpp.hpp>\n"
                # One class per executable: rosfix links a launched executable to its source
                # by the class and file, so shared class names would merge nodes.
                f"class {exe} : public rclcpp::Node {{\npublic:\n  {exe}() : Node(\"{node_name}\") {{\n"
                + "\n".join(body)
                + f"\n  }}\n{members}\n}};\n"
                f"int main(int argc, char ** argv) {{ rclcpp::init(argc, argv); rclcpp::spin(std::make_shared<{exe}>()); }}\n"
            )
            with open(os.path.join(d, "src", exe + ".cpp"), "w", encoding="utf-8") as f:
                f.write(src)
            launch.append(f'  <node pkg="{pkg}" exec="{exe}" name="{node_name}"/>')
        deps.discard(pkg)
        with open(os.path.join(d, "package.xml"), "w", encoding="utf-8") as f:
            f.write(f'<package format="3"><name>{pkg}</name><buildtool_depend>ament_cmake</buildtool_depend><depend>rclcpp</depend>'
                    + "".join(f"<depend>{x}</depend>" for x in sorted(deps))
                    + "<export><build_type>ament_cmake</build_type></export></package>\n")
        exes = " ".join(e for e, _ in nodes)
        with open(os.path.join(d, "CMakeLists.txt"), "w", encoding="utf-8") as f:
            f.write(f"project({pkg})\nfind_package(ament_cmake REQUIRED)\nfind_package(rclcpp REQUIRED)\n"
                    + "".join(f"add_executable({e} src/{e}.cpp)\n" for e, _ in nodes)
                    + f"install(TARGETS {exes} DESTINATION lib/${{PROJECT_NAME}})\n"
                    + "install(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\n" * (pkg == "bringup")
                    + "ament_package()\n")
    launch.append("</launch>")
    b = os.path.join(root, "bringup")
    os.makedirs(os.path.join(b, "launch"), exist_ok=True)
    with open(os.path.join(b, "package.xml"), "w", encoding="utf-8") as f:
        f.write("<package format=\"3\"><name>bringup</name><buildtool_depend>ament_cmake</buildtool_depend>"
                + "".join(f"<exec_depend>{p}</exec_depend>" for p in sorted(pkgs))
                + "<export><build_type>ament_cmake</build_type></export></package>\n")
    with open(os.path.join(b, "CMakeLists.txt"), "w", encoding="utf-8") as f:
        f.write("project(bringup)\nfind_package(ament_cmake REQUIRED)\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\nament_package()\n")
    with open(os.path.join(b, "launch", "system.launch.xml"), "w", encoding="utf-8") as f:
        f.write("\n".join(launch) + "\n")


def findings(rosfix, ws):
    r = subprocess.run([rosfix, "check", ws, "--no-ros", "--format", "json", "--fail-on", "never"],
                       capture_output=True, text=True, encoding="utf-8")
    return [(d["rule"], d["message"]) for d in json.loads(r.stdout)["diagnostics"]]


def rosdiscover_result(subject_dir):
    p = os.path.join(subject_dir, "error-report.csv")
    if not os.path.exists(p):
        return None
    rows = list(csv.reader(open(p, encoding="utf-8")))
    buggy = [r for r in rows if len(r) > 3 and r[1] == "buggy" and r[2] not in ("", "-")]
    fixed_clean = any(len(r) > 3 and r[1] == "fixed" and "NO RELEVANT ERROR" in r[3] for r in rows)
    return bool(buggy) and fixed_clean


def main(subjects, rosfix, out, closed_world=False):
    results = []
    for s in sorted(os.listdir(subjects)):
        d = os.path.join(subjects, s)
        bp, fp = os.path.join(d, "buggy.architecture.yml"), os.path.join(d, "fixed.architecture.yml")
        rd = rosdiscover_result(d)
        if not (os.path.getsize(bp) if os.path.exists(bp) else 0) or not (os.path.getsize(fp) if os.path.exists(fp) else 0):
            results.append({"subject": s, "portable": False, "rosdiscover": rd})
            continue
        buggy = yaml.safe_load(open(bp, encoding="utf-8")) or []
        fixed = yaml.safe_load(open(fp, encoding="utf-8")) or []
        truth = truth_names(buggy, fixed)
        wb, wf = os.path.join(out, s, "buggy"), os.path.join(out, s, "fixed")
        write_ws(buggy, wb, closed_world)
        write_ws(fixed, wf, closed_world)
        fb, ff = findings(rosfix, wb), findings(rosfix, wf)
        fixed_set = set(ff)
        hits = [f for f in fb if f not in fixed_set and any(re.search(rf"`{re.escape(t)}`|\b{re.escape(t)}\b", f[1]) for t in truth)]
        results.append({"subject": s, "portable": True, "nodes": len(buggy), "truth": truth,
                        "rosdiscover": rd, "rosfix": bool(hits),
                        "rosfix_findings": [{"rule": r, "message": m} for r, m in hits]})
        print(f"{s:14} nodes {len(buggy):3}  truth {len(truth):2}  rosdiscover {rd}  rosfix {bool(hits)} {[r for r, _ in hits]}")
    port = [r for r in results if r["portable"]]
    summary = {
        "subjects": len(results),
        "portable": len(port),
        "with_truth": sum(1 for r in port if r["truth"]),
        "rosfix_detected": sum(1 for r in port if r["rosfix"]),
        "rosdiscover_detected_on_portable": sum(1 for r in port if r["rosdiscover"]),
        "rosdiscover_detected_all": sum(1 for r in results if r["rosdiscover"]),
    }
    summary["closed_world"] = closed_world
    json.dump({"summary": summary, "results": results}, open(os.path.join(out, "results.json"), "w"), indent=1)
    print(json.dumps(summary))


if __name__ == "__main__":
    main(*sys.argv[1:4], closed_world="--closed-world" in sys.argv)
