//! Packaging agent: launch references vs. what packages build, install and declare.

use super::{Agent, Context};
use crate::diag::{Diagnostic, Fix, FixSafety, TextEdit};
use crate::facts::*;
use crate::resolve::{ImplStatus, resolve_lval};
use crate::rules::Severity;
use crate::source::{FileId, Loc};
use crate::util::closest;
use std::collections::{HashMap, HashSet};

pub struct PackagingAgent;

impl Agent for PackagingAgent {
    fn id(&self) -> &'static str {
        "packaging"
    }
    fn title(&self) -> &'static str {
        "Launch & packaging (executables, dependencies, installs, files)"
    }
    fn inputs(&self) -> &'static [crate::workspace::FileKind] {
        super::GRAPH_INPUTS
    }
    fn relevant(&self, cx: &Context) -> bool {
        !cx.ix.packages.is_empty()
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        camera_info_urls(cx, out);
        unregistered_component_classes(cx, out);
        interface_packages(cx, out);
        rosdep_keys(cx, out);
        for p in &cx.ix.packages {
            for (lib, loc) in &p.uninstalled_component_libs {
                out.push(
                    Diagnostic::new("L010", *loc, format!("library `{lib}` of package `{}` registers components but is never installed; containers cannot load it from the install space", p.name))
                        .help(format!("Add `install(TARGETS {lib} ARCHIVE DESTINATION lib LIBRARY DESTINATION lib RUNTIME DESTINATION bin)`.")),
                );
            }
        }
        unknown_executables(cx, out);
        missing_dependencies(cx, out);
        setup_cfg(cx, out);
        uninstalled_dirs(cx, out);
        missing_files(cx, out);
        missing_install_sources(cx, out);
        python_subpackages(cx, out);
        build_registration(cx, out);
        build_files(cx, out);
    }
}

fn in_pkg(p: &Package, file: &str) -> String {
    if p.dir.is_empty() {
        file.to_string()
    } else {
        format!("{}/{file}", p.dir)
    }
}

/// catkin_lint-style manifest/CMake consistency for ROS 2:
/// L018 `project()` name differs from package.xml; L019 the build type's build file is
/// missing; L020 a `<build_depend>` never found by CMake. A missing `ament_package()` is L014.
/// Dual ROS 1/ROS 2 packages and CMake files that pull in other CMake files are skipped where
/// the call could live elsewhere.
fn build_files(cx: &Context, out: &mut Vec<Diagnostic>) {
    for p in &cx.ix.packages {
        // Without `<build_type>` colcon builds the package as catkin (REP 149), not ament;
        // the index defaults it to ament_cmake for other checks, so look at the manifest.
        let declared = cx.ix.file(p.manifest).text.contains("<build_type>");
        if !p.ros1_deps.is_empty() || !declared {
            continue;
        }
        let (file, any_of): (&str, &[&str]) = match p.build_type {
            BuildType::AmentCmake | BuildType::Cmake => ("CMakeLists.txt", &["CMakeLists.txt"]),
            // setuptools also builds from setup.cfg or pyproject.toml alone.
            BuildType::AmentPython => ("setup.py", &["setup.py", "setup.cfg", "pyproject.toml"]),
            BuildType::Unknown => ("", &[]),
        };
        if !any_of.is_empty() && !any_of.iter().any(|f| cx.ix.exists_rel(&in_pkg(p, f))) {
            let ty = match p.build_type {
                BuildType::AmentCmake => "ament_cmake",
                BuildType::Cmake => "cmake",
                _ => "ament_python",
            };
            out.push(
                Diagnostic::new(
                    "L019",
                    p.manifest_name_loc,
                    format!(
                        "package `{}` declares build type {ty} but has no {file}; colcon cannot build it",
                        p.name
                    ),
                )
                .help("Add the build file, or correct `<build_type>` in `<export>` of package.xml."),
            );
            continue;
        }
        if p.build_type != BuildType::AmentCmake {
            continue;
        }
        let Some(cm) = p.cmake_file else { continue };
        let f = cx.ix.file(cm);
        let cmds = crate::extract::cmake::commands(&f.text);
        if cmds.is_empty() {
            continue;
        }
        let has = |n: &str| cmds.iter().any(|c| c.name == n);
        let found_args = |cmd: &str| -> Vec<&str> {
            cmds.iter()
                .filter(|c| c.name == cmd)
                .flat_map(|c| c.args.iter().map(|a| a.0.as_str()))
                .collect()
        };
        let finds = found_args("find_package");
        let elsewhere = has("include")
            || has("add_subdirectory")
            || cmds.iter().any(|c| c.name.starts_with("catkin_"))
            || finds.contains(&"catkin");
        let registered = has("ament_package") || has("ament_auto_package");
        // Several project() calls (a superbuild in one branch of an if) leave the name open.
        let projects = cmds.iter().filter(|c| c.name == "project").count();
        if registered
            && projects == 1
            && let Some((name, s, e)) = cmds
                .iter()
                .find(|c| c.name == "project" && c.loop_depth == 0)
                .and_then(|c| c.args.first().cloned())
            && !name.contains('$')
            && name != p.name
        {
            out.push(
                        Diagnostic::new(
                            "L018",
                            Loc::new(cm, s, e),
                            format!(
                                "project({name}) differs from the package name `{}` in package.xml; ament installs it as `{name}`, so `ros2 run {}` and `get_package_share_directory('{}')` fail",
                                p.name, p.name, p.name
                            ),
                        )
                        .fix(Fix {
                            description: format!("Rename the CMake project to `{}`", p.name),
                            safety: FixSafety::Suggestion,
                            edits: vec![TextEdit {
                                file: cm,
                                start: s,
                                end: e,
                                replacement: p.name.clone(),
                            }],
                        }),
                    );
        }
        // L020: only when this file is read completely and finds its dependencies by name.
        // Dependencies found by a wrapper (ament_cmake_auto, autoware_cmake and other
        // `*_cmake` packages whose macros find everything package.xml lists) are configured.
        let wrapper = cmds.iter().any(|c| c.name.starts_with("ament_auto_"))
            || finds
                .iter()
                .any(|f| f.ends_with("_cmake") && !f.starts_with("ament_cmake"));
        if elsewhere
            || wrapper
            || cmds
                .iter()
                .any(|c| c.loop_depth > 0 && c.name == "find_package")
        {
            continue;
        }
        let mut found: HashSet<&str> = cmds
            .iter()
            .filter(|c| c.name == "find_package")
            .filter_map(|c| c.args.first().map(|a| a.0.as_str()))
            .collect();
        // Exported to dependents (they find it), so it is configured.
        found.extend(found_args("ament_export_dependencies"));
        let workspace: HashSet<&str> = cx.ix.packages.iter().map(|q| q.name.as_str()).collect();
        for d in p.deps.iter().filter(|d| d.kind == DepKind::Build) {
            let n = d.name.as_str();
            if found.contains(n)
                || n.starts_with("ament_")
                || n.starts_with("rosidl_")
                || !looks_ros(n, &workspace)
            {
                continue;
            }
            out.push(Diagnostic::new(
                "L020",
                d.loc,
                format!(
                    "`<build_depend>{n}</build_depend>` in package `{}`, but CMakeLists.txt never calls find_package({n})",
                    p.name
                ),
            ));
        }
    }
}

/// A package whose directory another package's CMakeLists.txt builds with
/// `add_subdirectory` (slam_toolbox's `lib/karto_sdk`): its own package.xml is incidental.
fn built_by_parent(cx: &Context, p: &Package) -> bool {
    cx.ix.packages.iter().any(|q| {
        if q.dir == p.dir {
            return false;
        }
        let prefix = if q.dir.is_empty() {
            String::new()
        } else {
            format!("{}/", q.dir)
        };
        let Some(sub) = p.dir.strip_prefix(&prefix) else {
            return false;
        };
        q.cmake_file.is_some_and(|f| {
            cx.ix
                .file(f)
                .text
                .contains(&format!("add_subdirectory({sub}"))
        })
    })
}

/// L014-L017: what makes an installed package findable and buildable on a clean machine.
/// - L014: an ament_cmake package without `ament_package()` (unless CMakeLists.txt includes
///   other files, which may call it);
/// - L015: `find_package(x REQUIRED)` outside `if()` for a package declared only as
///   `<test_depend>`;
/// - L016: a declared ament_cmake package without an `ament_cmake*` build tool dependency;
/// - L017: an ament_python package whose setup.py never mentions the ament resource index.
fn build_registration(cx: &Context, out: &mut Vec<Diagnostic>) {
    for p in &cx.ix.packages {
        let cm = &p.cmake_build;
        if cm.catkin {
            continue;
        }
        if p.build_type == BuildType::AmentCmake {
            if let Some(f) = p.cmake_file
                && !cm.ament_package
                && !cm.delegates
                && !built_by_parent(cx, p)
            {
                let text = &cx.ix.file(f).text;
                let end = text.len();
                let nl = if text.is_empty() || text.ends_with('\n') {
                    ""
                } else {
                    "\n"
                };
                out.push(
                        Diagnostic::new(
                            "L014",
                            Loc::new(f, end, end),
                            format!("CMakeLists.txt of `{}` never calls `ament_package()`; the installed package is not in the ament index, so ROS 2 tools cannot find it", p.name),
                        )
                        .safe_fix("Add `ament_package()` at the end of CMakeLists.txt", f, end, end, format!("{nl}ament_package()\n")),
                    );
            }
            // Any non-test dependency on ament_cmake* makes rosdep install it, and any build
            // tool may bring it (`autoware_cmake`, `rosidl_default_generators`); ament_cmake's
            // own packages bootstrap it.
            let has_tool = p.deps.iter().any(|d| {
                (d.kind != DepKind::Test && d.name.starts_with("ament_cmake"))
                    || d.kind == DepKind::BuildTool
            });
            if p.build_type_declared
                && p.cmake_file.is_some()
                && !has_tool
                && !p.name.starts_with("ament_cmake")
            {
                let mut d = Diagnostic::new(
                    "L016",
                    p.manifest_name_loc,
                    format!(
                        "package `{}` is built with ament_cmake but declares no build tool; it relies on another dependency to bring `ament_cmake`",
                        p.name
                    ),
                );
                // Information only: no automatic edit.
                d = d
                    .help("Add `<buildtool_depend>ament_cmake</buildtool_depend>` to package.xml.");
                out.push(d);
            }
        }
        for (name, loc) in &cm.required_finds {
            let decl: Vec<DepKind> = p
                .deps
                .iter()
                .filter(|d| &d.name == name)
                .map(|d| d.kind)
                .collect();
            if !decl.is_empty() && decl.iter().all(|k| *k == DepKind::Test) {
                out.push(
                    Diagnostic::new(
                        "L015",
                        *loc,
                        format!("`{name}` is required by CMakeLists.txt of `{}` outside `if(BUILD_TESTING)`, but package.xml declares it only as `<test_depend>`; builds without test dependencies rely on another package bringing it", p.name),
                    )
                    .help("Move the `find_package` into `if(BUILD_TESTING)`, or declare the package with `<build_depend>`."),
                );
            }
        }
        if p.build_type == BuildType::AmentPython
            && let Some(sp) = p.python.as_ref().and_then(|i| i.setup_py)
            && !cx.ix.file(sp).text.contains("resource_index")
        {
            out.push(
                        Diagnostic::new(
                            "L017",
                            Loc::new(sp, 0, 0),
                            format!("setup.py of `{}` does not install the ament index marker (`share/ament_index/resource_index/packages`); `ros2 run` and `ros2 launch` report the package as not found", p.name),
                        )
                        .help("Add `('share/ament_index/resource_index/packages', ['resource/' + package_name])` to `data_files` and create the empty file `resource/<package>`."),
                    );
        }
    }
}

/// L011: `install(FILES|PROGRAMS|DIRECTORY x …)` where `x` does not exist: the install step
/// of `colcon build` fails ("file INSTALL cannot find").
/// L013: a `camera_info_url` that camera_info_manager cannot load: no `file://` or
/// `package://` scheme, or a `package://` file of a workspace package that does not exist.
/// The camera then runs uncalibrated, with only a warning. Values from parameter files and
/// literal launch parameters; substitutions and absolute `file://` paths are not checked.
fn camera_info_urls(cx: &Context, out: &mut Vec<Diagnostic>) {
    use crate::facts::{LaunchItem, LaunchParamSource, ParamValue};
    let mut urls: Vec<(String, Loc)> = Vec::new();
    for (f, pf) in &cx.ix.param_files {
        if cx.ix.external_files.contains(f) {
            continue;
        }
        for e in pf.sections.iter().flat_map(|s| &s.params) {
            if let (true, ParamValue::Str(v)) = (e.name.ends_with("camera_info_url"), &e.value) {
                urls.push((v.clone(), e.value_loc));
            }
        }
    }
    fn walk(items: &[LaunchItem], urls: &mut Vec<(String, Loc)>) {
        for it in items {
            match it {
                LaunchItem::Node(n) => {
                    for p in &n.params {
                        if let LaunchParamSource::Inline {
                            name, value, loc, ..
                        } = p
                            && let (true, Some(v)) =
                                (name.ends_with("camera_info_url"), value.as_lit())
                        {
                            urls.push((v.to_string(), *loc));
                        }
                    }
                }
                LaunchItem::Group { items, .. } | LaunchItem::Cond { items, .. } => {
                    walk(items, urls)
                }
                _ => {}
            }
        }
    }
    for (f, lf) in &cx.ix.launches {
        if !cx.ix.external_files.contains(f) {
            walk(&lf.items, &mut urls);
        }
    }
    let mut seen = HashSet::new();
    for (url, loc) in urls {
        if url.is_empty() || url.contains('$') || !seen.insert((loc, url.clone())) {
            continue;
        }
        let why = if let Some(rest) = url.strip_prefix("package://") {
            let Some((pkg, rel)) = rest.split_once('/') else {
                continue;
            };
            let Some(p) = cx.ix.packages.iter().find(|p| p.name == pkg) else {
                continue;
            };
            let base = if p.dir.is_empty() {
                cx.ix.root.clone()
            } else {
                cx.ix.root.join(&p.dir)
            };
            if base.join(rel).exists() {
                continue;
            }
            format!("`{rel}` does not exist in package `{pkg}`")
        } else if url.starts_with("file://") {
            continue;
        } else {
            "it has no `file://` or `package://` scheme".to_string()
        };
        out.push(
            Diagnostic::new("L013", loc, format!("camera_info_manager cannot load calibration `{url}`: {why}; the camera runs uncalibrated and logs only a warning"))
                .help("Use `package://<pkg>/<path>.yaml` (installed into the package's share directory) or `file:///absolute/path.yaml`."),
        );
    }
}

fn missing_install_sources(cx: &Context, out: &mut Vec<Diagnostic>) {
    for p in &cx.ix.packages {
        let mut seen = HashSet::new();
        for (path, loc) in &p.install_sources {
            if !seen.insert(path.as_str()) || cx.ix.exists_rel(path) || in_empty_dir(cx, path) {
                continue;
            }
            let shown = path.strip_prefix(&format!("{}/", p.dir)).unwrap_or(path);
            out.push(
                Diagnostic::new(
                    "L011",
                    *loc,
                    format!("`{shown}` is installed by package `{}` but does not exist; `colcon build` fails at the install step", p.name),
                )
                .help("Fix the path, create the file, or mark the rule OPTIONAL if the file is generated or platform-specific."),
            );
        }
    }
}

/// A missing path below a directory that exists but is empty: an uninitialised git
/// submodule (or vendored tree) in this checkout, not a broken install rule.
fn in_empty_dir(cx: &Context, rel: &str) -> bool {
    let mut dir = std::path::Path::new(rel).parent();
    while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
        let abs = cx.ix.root.join(d);
        if abs.is_dir() {
            return std::fs::read_dir(&abs).is_ok_and(|mut it| it.next().is_none());
        }
        dir = d.parent();
    }
    false
}

/// L012: setup.py lists `packages=[...]` by hand and leaves out a subpackage that exists:
/// it is not installed, so importing it from the install space fails.
fn python_subpackages(cx: &Context, out: &mut Vec<Diagnostic>) {
    for p in &cx.ix.packages {
        let Some((listed, loc)) = &p.setup_py_packages else {
            continue;
        };
        let mut missing = Vec::new();
        for top in listed.iter().filter(|t| !t.contains('.')) {
            let rel = if p.dir.is_empty() {
                top.clone()
            } else {
                format!("{}/{top}", p.dir)
            };
            for sub in python_packages_under(&cx.ix.root.join(&rel), top, 0) {
                if !listed.contains(&sub) && !missing.contains(&sub) {
                    missing.push(sub);
                }
            }
        }
        if missing.is_empty() {
            continue;
        }
        let names = missing
            .iter()
            .map(|m| format!("`{m}`"))
            .collect::<Vec<_>>()
            .join(", ");
        out.push(
            Diagnostic::new(
                "L012",
                *loc,
                format!("setup.py of `{}` lists its Python packages by hand and leaves out {names}; they are not installed, so importing them fails", p.name),
            )
            .help("Use `packages=find_packages(exclude=['test'])`, or add the missing packages to the list."),
        );
    }
}

/// Dotted names of the Python packages (directories with `__init__.py`) below `dir`, whose
/// own dotted name is `name`. Test and cache directories are not packages that get installed.
fn python_packages_under(dir: &std::path::Path, name: &str, depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    if depth > 6 || !dir.join("__init__.py").is_file() {
        return out;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    let mut subdirs: Vec<(String, std::path::PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.file_name().to_str()?.to_string(), e.path())))
        .filter(|(n, _)| {
            !matches!(n.as_str(), "test" | "tests" | "__pycache__") && !n.starts_with('.')
        })
        .collect();
    subdirs.sort();
    for (sub, path) in subdirs {
        let dotted = format!("{name}.{sub}");
        if path.join("__init__.py").is_file() {
            out.push(dotted.clone());
            out.extend(python_packages_under(&path, &dotted, depth + 1));
        }
    }
    out
}

fn unknown_executables(cx: &Context, out: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for (_, _, n) in cx.graph.instances() {
        if !seen.insert(n.decl.loc) || cx.ix.external_files.contains(&n.decl.loc.file) {
            continue;
        }
        if n.decl.kind == LaunchNodeKind::Composable {
            // Components have a plugin, not an executable.
            let Some(pkg) = &n.pkg else { continue };
            let Some(p) = cx.ix.package_by_name(pkg) else {
                continue;
            };
            let Some(plugin) = n
                .decl
                .plugin
                .as_ref()
                .and_then(|x| resolve_lval(x, &Default::default()))
            else {
                continue;
            };
            // A package whose CMake never calls rclcpp_components_register_node(s) registers
            // no components at all (and its registrations cannot hide in unresolved variables).
            let registers_none = p.plugin_classes.is_empty()
                && p.cmake_file
                    .is_some_and(|f| !cx.ix.file(f).text.contains("rclcpp_components_register"));
            if p.executables_complete
                && (!p.plugin_classes.is_empty() || registers_none)
                && !p.plugin_classes.contains(&plugin)
            {
                let mut d = Diagnostic::new(
                    "L001",
                    n.decl.loc,
                    if registers_none {
                        format!(
                            "component `{plugin}` is loaded, but package `{pkg}` registers no components (no `rclcpp_components_register_nodes` in its CMakeLists.txt); the container cannot load it"
                        )
                    } else {
                        format!("component `{plugin}` is not registered by package `{pkg}`")
                    },
                );
                if let Some(c) = closest(&plugin, p.plugin_classes.iter().map(|s| s.as_str())) {
                    d = d.help(format!("Did you mean `{c}`?"));
                }
                out.push(d);
            }
            continue;
        }
        let (Some(pkg), Some(exec)) = (&n.pkg, &n.exec) else {
            continue;
        };
        if n.impl_status == ImplStatus::External {
            installed_executable(cx, n, pkg, exec, out);
            continue;
        }
        let Some(p) = cx.ix.package_by_name(pkg) else {
            continue;
        };
        if !p.executables_complete {
            continue;
        }
        match p.executables.iter().find(|e| e.name == *exec) {
            None => {
                let mut d = Diagnostic::new(
                    "L001",
                    n.decl.loc,
                    format!("package `{pkg}` has no executable `{exec}`"),
                );
                if let Some(span) = super::value_span(cx.ix, n.decl.loc, exec) {
                    d = d.repair(
                        span,
                        exec.as_str(),
                        p.executables
                            .iter()
                            .filter(|e| e.installed)
                            .map(|e| e.name.clone())
                            .collect(),
                    );
                }
                if let Some(c) = closest(exec, p.executables.iter().map(|e| e.name.as_str())) {
                    d = d.help(format!("Did you mean `{c}`?"));
                } else if !p.executables.is_empty() {
                    let names: Vec<&str> = p
                        .executables
                        .iter()
                        .map(|e| e.name.as_str())
                        .take(8)
                        .collect();
                    d = d.help(format!("Executables in `{pkg}`: {}", names.join(", ")));
                }
                out.push(d);
            }
            Some(e)
                if !e.installed
                    && p.install_rules_complete
                    && p.build_type != BuildType::AmentPython =>
            {
                out.push(
                    Diagnostic::new("L001", n.decl.loc, format!("`{exec}` is built by `{pkg}` but never installed into `lib/{pkg}`, so it cannot be launched"))
                        .related(e.loc, "target defined here")
                        .help(format!("Add `install(TARGETS {exec} DESTINATION lib/${{PROJECT_NAME}})`.")),
                );
            }
            _ => {}
        }
    }
}

/// A launched package that is not in the workspace: check it against the installed ROS.
fn installed_executable(
    cx: &Context,
    n: &crate::resolve::NodeInstance,
    pkg: &str,
    exec: &str,
    out: &mut Vec<Diagnostic>,
) {
    let env = &cx.ix.installed;
    if env.is_empty() {
        // No ROS installation visible: nothing to compare against. The knowledge pack is no
        // substitute: its executable lists miss names registered through CMake macros
        // (`rclcpp_components_register_node(... EXECUTABLE)`, ros_gz_bridge's
        // `parameter_bridge`, controller_manager's `spawner`), measured on the corpus.
        return;
    }
    let Some(ip) = env.get(pkg) else {
        let mut d = Diagnostic::new(
            "L001",
            n.decl.loc,
            format!("package `{pkg}` is neither in this workspace nor installed in the ROS environment"),
        )
        .severity(Severity::Warning)
        .help("Install it (e.g. `rosdep install --from-paths src -y --ignore-src`) or fix the package name.");
        if let Some(c) = closest(pkg, env.packages.keys().map(|s| s.as_str())) {
            d = d.help(format!("Did you mean the installed package `{c}`?"));
        }
        out.push(d);
        return;
    };
    match n.decl.kind {
        LaunchNodeKind::Composable => {
            let Some(plugin) = n
                .decl
                .plugin
                .as_ref()
                .and_then(|x| resolve_lval(x, &Default::default()))
            else {
                return;
            };
            if !ip.components.is_empty() && !ip.components.contains(&plugin) {
                let mut d = Diagnostic::new(
                    "L001",
                    n.decl.loc,
                    format!("installed package `{pkg}` registers no component `{plugin}`"),
                );
                if let Some(c) = closest(&plugin, ip.components.iter().map(|s| s.as_str())) {
                    d = d.help(format!("Did you mean `{c}`?"));
                }
                out.push(d);
            }
        }
        _ => {
            if !ip.executables.is_empty() && !ip.executables.iter().any(|e| e == exec) {
                let mut d = Diagnostic::new(
                    "L001",
                    n.decl.loc,
                    format!("installed package `{pkg}` has no executable `{exec}`"),
                );
                if let Some(span) = super::value_span(cx.ix, n.decl.loc, exec) {
                    d = d.repair(span, exec, ip.executables.clone());
                }
                if let Some(c) = closest(exec, ip.executables.iter().map(|s| s.as_str())) {
                    d = d.help(format!("Did you mean `{c}`?"));
                } else {
                    d = d.help(format!(
                        "Executables in `{pkg}`: {}",
                        ip.executables
                            .iter()
                            .take(8)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                out.push(d);
            }
        }
    }
}

/// Common ROS packages, so that `find_package`/`import` checks ignore system libraries.
fn looks_ros(name: &str, workspace: &HashSet<&str>) -> bool {
    const KNOWN: &[&str] = &[
        "rclcpp",
        "rclcpp_components",
        "rclcpp_action",
        "rclcpp_lifecycle",
        "rclpy",
        "rcl",
        "rcutils",
        "rmw",
        "tf2",
        "tf2_ros",
        "tf2_ros_py",
        "tf2_geometry_msgs",
        "tf2_eigen",
        "tf2_sensor_msgs",
        "tf2_kdl",
        "launch",
        "launch_ros",
        "ament_index_cpp",
        "ament_index_python",
        "pluginlib",
        "class_loader",
        "message_filters",
        "image_transport",
        "cv_bridge",
        "pcl_conversions",
        "pcl_ros",
        "laser_geometry",
        "angles",
        "urdf",
        "kdl_parser",
        "robot_state_publisher",
        "controller_interface",
        "hardware_interface",
        "controller_manager",
        "realtime_tools",
        "control_toolbox",
        "generate_parameter_library",
        "nav2_util",
        "nav2_core",
        "nav2_costmap_2d",
        "nav2_common",
        "behaviortree_cpp",
        "behaviortree_cpp_v3",
        "rosidl_default_generators",
        "rosidl_default_runtime",
        "builtin_interfaces",
        "xacro",
        "rviz2",
        "rviz_common",
        "rviz_default_plugins",
        "moveit_core",
        "moveit_ros_planning_interface",
    ];
    workspace.contains(name)
        || KNOWN.contains(&name)
        || ["_msgs", "_srvs", "_interfaces", "_action", "_actions"]
            .iter()
            .any(|s| name.ends_with(s))
}

fn dep_kinds_ok(kind: UseKind, d: DepKind) -> bool {
    match kind {
        UseKind::CmakeFindPackage => !matches!(d, DepKind::Exec),
        UseKind::PythonImport | UseKind::LaunchReference | UseKind::LaunchImport => {
            matches!(d, DepKind::Depend | DepKind::Exec | DepKind::Test)
        }
    }
}

fn missing_dependencies(cx: &Context, out: &mut Vec<Diagnostic>) {
    let workspace: HashSet<&str> = cx.ix.packages.iter().map(|p| p.name.as_str()).collect();
    // Launch references, collected statically from each package's launch files.
    let mut launch_uses: HashMap<usize, Vec<PackageUse>> = HashMap::new();
    for (fid, lf) in &cx.ix.launches {
        let Some(p) = cx.ix.file_pkg.get(*fid).copied().flatten() else {
            continue;
        };
        let mut v = Vec::new();
        collect_launch_refs(&lf.items, &mut v);
        launch_uses.entry(p).or_default().extend(v);
    }
    for (pi, p) in cx.ix.packages.iter().enumerate() {
        let mut reported = HashSet::new();
        let via_meta = metapackage_closure(cx, p);
        let uses = p
            .uses
            .iter()
            .cloned()
            .chain(launch_uses.remove(&pi).unwrap_or_default());
        for u in uses {
            // Anything a launch file starts or includes is a ROS package by definition; for
            // find_package/import the heuristic keeps system libraries (Eigen, numpy, …) out.
            let ros = u.kind == UseKind::LaunchReference || looks_ros(&u.name, &workspace);
            if u.name == p.name
                || u.name.is_empty()
                || !ros
                || u.name.starts_with("ament_cmake")
                || u.name.starts_with("ament_lint")
            {
                continue;
            }
            if p.deps
                .iter()
                .any(|d| d.name == u.name && dep_kinds_ok(u.kind, d.kind))
            {
                continue;
            }
            // Declared for ROS 1 only: the use sits in the ROS 1 branch of a dual build.
            if p.ros1_deps.contains(&u.name) {
                continue;
            }
            // Runtime uses satisfied through a workspace metapackage (e.g. nav2_bringup → navigation2).
            if u.kind != UseKind::CmakeFindPackage && via_meta.contains(u.name.as_str()) {
                continue;
            }
            if !reported.insert(u.name.clone()) {
                continue;
            }
            let (tag, why) = match u.kind {
                UseKind::CmakeFindPackage => (
                    "depend",
                    "found with find_package()/ament_target_dependencies()",
                ),
                UseKind::PythonImport => ("depend", "imported by Python code"),
                UseKind::LaunchReference => ("exec_depend", "used by a launch file"),
                UseKind::LaunchImport => ("exec_depend", "imported by a launch file"),
            };
            let mut d = Diagnostic::new(
                "L002",
                u.loc,
                format!(
                    "`{}` is {why} in package `{}` but not declared in its package.xml",
                    u.name, p.name
                ),
            );
            if let Some(f) = insert_dependency(cx, p, tag, &u.name) {
                d = d.fix(f);
            }
            if u.kind == UseKind::LaunchImport {
                d = d.severity(Severity::Info);
            }
            out.push(d);
        }
    }
}

/// Packages reachable through exec/depend edges of workspace packages this package depends on.
fn metapackage_closure<'a>(cx: &'a Context, p: &'a Package) -> HashSet<&'a str> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = p
        .deps
        .iter()
        .filter(|d| matches!(d.kind, DepKind::Exec | DepKind::Depend))
        .map(|d| d.name.as_str())
        .collect();
    while let Some(n) = stack.pop() {
        if !seen.insert(n) {
            continue;
        }
        if let Some(q) = cx.ix.package_by_name(n) {
            stack.extend(
                q.deps
                    .iter()
                    .filter(|d| matches!(d.kind, DepKind::Exec | DepKind::Depend))
                    .map(|d| d.name.as_str()),
            );
        }
    }
    seen
}

fn collect_launch_refs(items: &[LaunchItem], out: &mut Vec<PackageUse>) {
    fn shares(v: &LVal, loc: Loc, out: &mut Vec<PackageUse>) {
        match v {
            LVal::PkgShare(p) | LVal::PkgPrefix(p) => out.push(PackageUse {
                name: p.clone(),
                kind: UseKind::LaunchReference,
                loc,
            }),
            LVal::Concat(xs) | LVal::PathJoin(xs) => xs.iter().for_each(|x| shares(x, loc, out)),
            _ => {}
        }
    }
    for it in items {
        match it {
            LaunchItem::Node(n) => {
                if let LVal::Lit(p) = &n.pkg {
                    out.push(PackageUse {
                        name: p.clone(),
                        kind: UseKind::LaunchReference,
                        loc: n.loc,
                    });
                }
                for s in &n.params {
                    if let LaunchParamSource::File { path, loc, .. } = s {
                        shares(path, *loc, out);
                    }
                }
            }
            LaunchItem::Include { path, loc, .. } => shares(path, *loc, out),
            LaunchItem::Group { items, .. } | LaunchItem::Cond { items, .. } => {
                collect_launch_refs(items, out)
            }
            _ => {}
        }
    }
}

/// Inserts `<tag>name</tag>` after the last dependency element of package.xml (or after
/// `<name>`): on a new line with the same indentation when that element ends its line,
/// otherwise directly after the element, so it always stays inside `<package>`.
fn insert_dependency(cx: &Context, p: &Package, tag: &str, name: &str) -> Option<Fix> {
    let f = cx.ix.file(p.manifest);
    let anchor = p
        .deps
        .iter()
        .map(|d| d.loc.end)
        .max()
        .unwrap_or(p.manifest_name_loc.end);
    let rest_of_line = f.text[anchor..].split('\n').next().unwrap_or("");
    let element = format!("<{tag}>{name}</{tag}>");
    let (start, replacement) = if rest_of_line.trim().is_empty() && f.text[anchor..].contains('\n')
    {
        let line_end = anchor + rest_of_line.len() + 1;
        let (line, _) = f.line_col(anchor);
        let indent: String = f
            .line_text(line)
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect();
        let eol = if rest_of_line.ends_with('\r') {
            "\r\n"
        } else {
            "\n"
        };
        (line_end, format!("{indent}{element}{eol}"))
    } else {
        (anchor, element.clone())
    };
    Some(Fix {
        description: format!("Add `{element}` to package.xml"),
        safety: FixSafety::Safe,
        edits: vec![TextEdit {
            file: p.manifest,
            start,
            end: start,
            replacement,
        }],
    })
}

fn setup_cfg(cx: &Context, out: &mut Vec<Diagnostic>) {
    for p in &cx.ix.packages {
        let Some(py) = &p.python else { continue };
        if p.build_type != BuildType::AmentPython
            || !py.has_console_scripts
            || py.setup_cfg_install_scripts_ok
        {
            continue;
        }
        let block = format!(
            "[develop]\nscript_dir=$base/lib/{0}\n[install]\ninstall_scripts=$base/lib/{0}\n",
            p.name
        );
        match py.setup_cfg {
            Some(cfg) => {
                let f = cx.ix.file(cfg);
                let has_install = f
                    .text
                    .lines()
                    .any(|l| l.trim().eq_ignore_ascii_case("[install]"));
                let mut d = Diagnostic::new(
                    "L003",
                    Loc::new(cfg, 0, 0),
                    format!(
                        "setup.cfg of `{}` does not install console scripts into `lib/{}`; `ros2 run`/`ros2 launch` will not find them",
                        p.name, p.name
                    ),
                );
                if !has_install {
                    let end = f.text.len();
                    let sep = if f.text.ends_with('\n') || f.text.is_empty() {
                        ""
                    } else {
                        "\n"
                    };
                    d = d.safe_fix(
                        "Add the [develop]/[install] script directories",
                        cfg,
                        end,
                        end,
                        format!("{sep}{block}"),
                    );
                } else {
                    d = d.help(format!(
                        "Set `install_scripts=$base/lib/{}` in the [install] section.",
                        p.name
                    ));
                }
                out.push(d);
            }
            None => {
                let loc = py.console_scripts_loc.unwrap_or(Loc::new(p.manifest, 0, 0));
                out.push(
                    Diagnostic::new("L003", loc, format!("package `{}` has console scripts but no setup.cfg; they will be installed to `bin/` where ros2 cannot find them", p.name))
                        .help(format!("Create `{}/setup.cfg` containing:\n{block}", if p.dir.is_empty() { "." } else { &p.dir })),
                );
            }
        }
    }
}

/// L009: package.xml dependencies `rosdep install` cannot resolve: neither a package released
/// in the distribution, a rosdep system key, nor a package of this workspace. Only with a known
/// distribution. A near-miss of a real key is a warning (typo); anything else is info, since it
/// may come from another workspace or a `--skip-keys` list.
fn rosdep_keys(cx: &Context, out: &mut Vec<Diagnostic>) {
    let Some(distro) = cx.ix.installed.distro.as_deref() else {
        return;
    };
    let Some(keys) = crate::pack::rosdep_keys(distro) else {
        return;
    };
    let workspace: HashSet<&str> = cx.ix.packages.iter().map(|p| p.name.as_str()).collect();
    for p in &cx.ix.packages {
        let mut seen = HashSet::new();
        for d in &p.deps {
            let n = d.name.as_str();
            if n.is_empty()
                || n.contains('$')
                || workspace.contains(n)
                || keys.contains(n)
                || !seen.insert(n)
            {
                continue;
            }
            let near = closest(n, keys.iter().map(String::as_str));
            let mut diag = Diagnostic::new(
                "L009",
                d.loc,
                format!(
                    "`{n}` (package `{}`) is not a rosdep key or a released package of this ROS distribution, nor a workspace package; `rosdep install` cannot resolve it",
                    p.name
                ),
            );
            match near {
                Some(c) => diag = diag.help(format!("Did you mean `{c}`?")),
                None => {
                    diag = diag
                        .severity(Severity::Info)
                        .help("If it comes from another workspace, add it there or pass it to `rosdep install --skip-keys`.")
                }
            }
            out.push(diag);
        }
    }
}

/// L007: interface files and `rosidl_generate_interfaces` disagree.
/// L008: a package generates interfaces but is not in the `rosidl_interface_packages` group.
fn interface_packages(cx: &Context, out: &mut Vec<Diagnostic>) {
    for p in &cx.ix.packages {
        if p.build_type != BuildType::AmentCmake {
            continue;
        }
        let prefix = if p.dir.is_empty() {
            String::new()
        } else {
            format!("{}/", p.dir)
        };
        // Interface files of this package in its msg/, srv/ and action/ folders.
        let own: Vec<String> = cx
            .ix
            .interface_files
            .iter()
            .filter_map(|f| f.strip_prefix(&prefix))
            .filter(|r| {
                matches!(r.split('/').next(), Some("msg" | "srv" | "action"))
                    && r.matches('/').count() == 1
            })
            .map(str::to_string)
            .collect();
        let cmake_text = p
            .cmake_file
            .map(|f| cx.ix.file(f).text.as_str())
            .unwrap_or_default();
        let Some(call) = &p.rosidl else {
            // Interface files but no generation at all (ROS 1 and included-cmake setups excluded).
            if !own.is_empty()
                && p.executables_complete
                && p.cmake_file.is_some()
                && !cmake_text.contains("rosidl_generate_interfaces")
                && !cmake_text.contains("add_message_files")
                && !cmake_text.contains("include(")
            {
                out.push(
                    Diagnostic::new(
                        "L007",
                        p.manifest_name_loc,
                        format!("package `{}` has interface files ({}) but never calls `rosidl_generate_interfaces`; no code is generated for them", p.name, own.join(", ")),
                    )
                    .help("Add `find_package(rosidl_default_generators REQUIRED)` and `rosidl_generate_interfaces(${PROJECT_NAME} …)` to CMakeLists.txt."),
                );
            }
            continue;
        };
        let manifest = &cx.ix.file(p.manifest).text;
        if !call.skip_group_check && !manifest.contains("rosidl_interface_packages") {
            out.push(
                Diagnostic::new(
                    "L008",
                    p.manifest_name_loc,
                    format!("package `{}` generates interfaces but its package.xml does not declare `<member_of_group>rosidl_interface_packages</member_of_group>`; CMake configuration fails", p.name),
                )
                .help("Add `<member_of_group>rosidl_interface_packages</member_of_group>` (and `rosidl_default_generators` / `rosidl_default_runtime` dependencies) to package.xml."),
            );
        }
        for f in call
            .files
            .iter()
            .filter(|f| [".msg", ".srv", ".action"].iter().any(|e| f.ends_with(e)))
        {
            if !own.contains(f)
                && !cx
                    .ix
                    .interface_files
                    .iter()
                    .any(|x| *x == format!("{prefix}{f}"))
            {
                out.push(
                    Diagnostic::new("L007", call.loc, format!("`rosidl_generate_interfaces` lists `{f}`, which does not exist in package `{}`; CMake configuration fails", p.name))
                        .severity(Severity::Error),
                );
            }
        }
        if call.complete {
            for f in own.iter().filter(|f| !call.files.contains(f)) {
                out.push(Diagnostic::new(
                    "L007",
                    call.loc,
                    format!("`{f}` is not listed in `rosidl_generate_interfaces`, so no code is generated for it; users of the type fail to build"),
                ));
            }
        }
    }
}

/// L006: a class registered as a component in CMake whose sources never use
/// `RCLCPP_COMPONENTS_REGISTER_NODE(<class>)`: the class loader finds no factory for it.
fn unregistered_component_classes(cx: &Context, out: &mut Vec<Diagnostic>) {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"RCLCPP_COMPONENTS_REGISTER_NODE\s*\(\s*(?:::)?([A-Za-z_][\w:]*)\s*\)")
            .expect("valid regex")
    });
    for (pi, p) in cx.ix.packages.iter().enumerate() {
        let Some(cm) = p.cmake_file else { continue };
        let registered: Vec<&String> = p
            .plugin_classes
            .iter()
            .filter(|c| c.contains("::") && !c.contains('$'))
            .collect();
        if registered.is_empty() || !cx.ix.file(cm).text.contains("rclcpp_components_register") {
            continue; // (pluginlib-only packages register plugins, not components)
        }
        let macros: HashSet<String> = cx
            .ix
            .code
            .keys()
            .filter(|f| cx.ix.file_pkg.get(**f).copied().flatten() == Some(pi))
            .flat_map(|f| {
                re.captures_iter(&cx.ix.file(*f).text)
                    .map(|c| c[1].to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
        let cm_text = &cx.ix.file(cm).text;
        for cls in registered {
            if macros.contains(cls.as_str()) || !cm_text.contains(cls.as_str()) {
                continue; // registered via pluginlib XML, not CMake: not ours to check
            }
            let start = cm_text.find(cls.as_str()).unwrap_or(0);
            let mut d = Diagnostic::new(
                "L006",
                Loc::new(cm, start, start + cls.len()),
                format!("`{cls}` is registered as a component, but no source file of package `{}` contains `RCLCPP_COMPONENTS_REGISTER_NODE({cls})`; loading it fails", p.name),
            )
            .help("Add `#include <rclcpp_components/register_node_macro.hpp>` and `RCLCPP_COMPONENTS_REGISTER_NODE(…)` to the class's source file.");
            if let Some(c) = closest(cls, macros.iter().map(String::as_str)) {
                d = d.help(format!("The sources register `{c}`; did you mean that?"));
            }
            out.push(d);
        }
    }
}

fn uninstalled_dirs(cx: &Context, out: &mut Vec<Diagnostic>) {
    // dir references per package: "launch" whenever the package has launch files, plus share paths used by launch files.
    let mut wanted: HashMap<usize, HashMap<String, Loc>> = HashMap::new();
    // Test launch files and ROS 1 launch files (`.launch`, `.test`) are not run from the
    // install space, so they do not need anything installed.
    let runtime = |fid: FileId| {
        let rel = &cx.ix.file(fid).rel_path;
        !(cx.config.is_test_path(rel) || rel.ends_with(".launch") || rel.ends_with(".test"))
    };
    for fid in cx.ix.launches.keys().copied().filter(|f| runtime(*f)) {
        let fid = &fid;
        let Some(pi) = cx.ix.file_pkg.get(*fid).copied().flatten() else {
            continue;
        };
        let p = &cx.ix.packages[pi];
        let rel = &cx.ix.file(*fid).rel_path;
        let inner = rel.strip_prefix(&format!("{}/", p.dir)).unwrap_or(rel);
        if let Some((top, _)) = inner.split_once('/') {
            wanted
                .entry(pi)
                .or_default()
                .entry(top.to_string())
                .or_insert(Loc::new(*fid, 0, 0));
        }
    }
    for root in cx.graph.roots.iter().filter(|r| runtime(r.root)) {
        for n in &root.nodes {
            for s in &n.decl.params {
                if let LaunchParamSource::File { path, loc, .. } = s
                    && let Some(r) = resolve_lval(path, &Default::default())
                    && let Some(rest) = r.strip_prefix("@share:")
                    && let Some((pkg, sub)) = rest.split_once('/')
                    && let (Some(pi), Some((top, _))) = (
                        cx.ix.packages.iter().position(|p| p.name == pkg),
                        sub.split_once('/'),
                    )
                {
                    wanted
                        .entry(pi)
                        .or_default()
                        .entry(top.to_string())
                        .or_insert(*loc);
                }
            }
        }
    }
    let mut keys: Vec<_> = wanted.into_iter().collect();
    keys.sort_by_key(|(k, _)| *k);
    for (pi, dirs) in keys {
        let p = &cx.ix.packages[pi];
        if !p.install_rules_complete || p.installed_share_dirs.iter().any(|d| d == ".") {
            continue;
        }
        let build_file: Option<FileId> =
            p.cmake_file.or(p.python.as_ref().and_then(|x| x.setup_py));
        let Some(bf) = build_file else { continue };
        let mut dirs: Vec<_> = dirs.into_iter().collect();
        dirs.sort();
        for (dir, used_at) in dirs {
            if p.installed_share_dirs.iter().any(|d| d == &dir)
                || !cx.ix.exists_rel(&if p.dir.is_empty() {
                    dir.clone()
                } else {
                    format!("{}/{dir}", p.dir)
                })
            {
                continue;
            }
            let mut d = Diagnostic::new(
                "L004",
                Loc::new(bf, 0, 0),
                format!(
                    "`{dir}/` of package `{}` is used at runtime but never installed into share/{}",
                    p.name, p.name
                ),
            )
            .related(used_at, format!("`{dir}/` used here"));
            if p.cmake_file == Some(bf) {
                let f = cx.ix.file(bf);
                if let Some(pos) = f
                    .text
                    .find("ament_package(")
                    .or_else(|| f.text.find("ament_auto_package("))
                    && !f.text[pos..].starts_with("ament_auto")
                {
                    d = d.safe_fix(
                        format!("Install `{dir}/` before ament_package()"),
                        bf,
                        pos,
                        pos,
                        format!("install(DIRECTORY {dir} DESTINATION share/${{PROJECT_NAME}})\n\n"),
                    );
                }
            } else {
                d = d.help(format!("Add `(os.path.join('share', package_name, '{dir}'), glob('{dir}/*'))` to data_files in setup.py."));
            }
            out.push(d);
        }
    }
}

fn missing_files(cx: &Context, out: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for root in &cx.graph.roots {
        for (rel, loc) in &root.missing_files {
            if seen.insert((rel.clone(), *loc)) {
                let fname = rel.rsplit('/').next().unwrap_or(rel);
                let dir = rel.rsplit_once('/').map_or("", |x| x.0);
                let siblings: Vec<String> = cx
                    .ix
                    .files_under(dir)
                    .map(|i| {
                        cx.ix
                            .file(i)
                            .rel_path
                            .rsplit('/')
                            .next()
                            .unwrap_or("")
                            .to_string()
                    })
                    .collect();
                let mut d = Diagnostic::new("L005", *loc, format!("`{rel}` does not exist"));
                if let Some(c) = closest(fname, siblings.iter().map(|s| s.as_str())) {
                    d = d.help(format!("Did you mean `{c}`?"));
                }
                out.push(d);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    #[test]
    fn manifest_and_cmake_agree() {
        let pkg = |name: &str, extra: &str| {
            format!(
                "<package format=\"3\"><name>{name}</name>{extra}<export><build_type>ament_cmake</build_type></export></package>"
            )
        };
        let d = analyze_files(&[
            // L018: project name differs.
            ("a/package.xml", &pkg("a_driver", "<depend>rclcpp</depend>")),
            (
                "a/CMakeLists.txt",
                "cmake_minimum_required(VERSION 3.8)\nproject(a_drv)\nfind_package(rclcpp REQUIRED)\nament_package()\n",
            ),
            // L019: no CMakeLists.txt at all.
            ("c/package.xml", &pkg("c", "")),
            // A superbuild switch and a pyproject-only Python package: nothing.
            ("k/package.xml", &pkg("k", "")),
            (
                "k/CMakeLists.txt",
                "if(SUPER)\nproject(SUPERBUILD NONE)\nelse()\nproject(k)\nendif()\nament_package()\n",
            ),
            (
                "m/package.xml",
                "<package format=\"3\"><name>m</name><export><build_type>ament_python</build_type></export></package>",
            ),
            ("m/pyproject.toml", "[project]\nname='m'\n"),
            // L020: build_depend never found; the found one and system libraries are fine.
            (
                "e/package.xml",
                &pkg(
                    "e",
                    "<build_depend>geometry_msgs</build_depend><build_depend>rclcpp</build_depend><build_depend>eigen</build_depend>",
                ),
            ),
            (
                "e/CMakeLists.txt",
                "project(e)\nfind_package(rclcpp REQUIRED)\nament_package()\n",
            ),
            // Correct, with variables and helpers that hide the calls: nothing.
            (
                "f/package.xml",
                &pkg("f", "<build_depend>nav_msgs</build_depend>"),
            ),
            (
                "f/CMakeLists.txt",
                "project(f)\nfind_package(ament_cmake_auto REQUIRED)\nament_auto_find_build_dependencies()\nament_auto_package()\n",
            ),
            ("g/package.xml", &pkg("g", "")),
            (
                "g/CMakeLists.txt",
                "project(${NAME})\ninclude(cmake/common.cmake)\n",
            ),
            // No <build_type>: a catkin package (REP 149), not checked.
            (
                "h/package.xml",
                "<package format=\"2\"><name>h</name></package>",
            ),
            (
                "h/CMakeLists.txt",
                "project(h)\nfind_package(catkin REQUIRED)\ncatkin_metapackage()\n",
            ),
            // A wrapper finds the dependencies; an exported one is configured.
            (
                "i/package.xml",
                &pkg("i", "<build_depend>rclcpp</build_depend>"),
            ),
            (
                "i/CMakeLists.txt",
                "project(i)\nfind_package(autoware_cmake REQUIRED)\nautoware_package()\nament_auto_package()\n",
            ),
            (
                "j/package.xml",
                &pkg("j", "<build_depend>fmi_adapter_msgs</build_depend>"),
            ),
            (
                "j/CMakeLists.txt",
                "project(j)\nfind_package(ament_cmake REQUIRED)\nament_export_dependencies(fmi_adapter_msgs)\nament_package()\n",
            ),
        ]);
        let at = |rule: &str| -> Vec<String> {
            d.iter()
                .filter(|x| x.rule == rule)
                .map(|x| x.message.clone())
                .collect()
        };
        assert_eq!(at("L018").len(), 1, "{d:#?}");
        assert!(at("L018")[0].contains("project(a_drv)"));
        let l018 = d.iter().find(|x| x.rule == "L018").unwrap();
        assert_eq!(l018.fix.as_ref().unwrap().edits[0].replacement, "a_driver");
        assert_eq!(at("L019").len(), 1, "{d:#?}");
        assert!(at("L019")[0].contains("`c`"));
        assert_eq!(at("L020").len(), 1, "{d:#?}");
        assert!(at("L020")[0].contains("geometry_msgs"));
    }

    fn rules(files: &[(&str, &str)]) -> Vec<&'static str> {
        let mut v: Vec<&'static str> = analyze_files(files)
            .iter()
            .map(|d| d.rule)
            .filter(|r| matches!(*r, "L014" | "L015" | "L016" | "L017"))
            .collect();
        v.sort();
        v
    }

    const XML_OK: &str = "<package format=\"3\"><name>p</name><buildtool_depend>ament_cmake</buildtool_depend><depend>rclcpp</depend><test_depend>ament_cmake_gtest</test_depend><export><build_type>ament_cmake</build_type></export></package>";

    #[test]
    fn cmake_registration_and_test_dependencies() {
        let good = "project(p)\nfind_package(ament_cmake REQUIRED)\nfind_package(rclcpp REQUIRED)\nif(BUILD_TESTING)\n  find_package(ament_cmake_gtest REQUIRED)\nendif()\nament_package()\n";
        assert!(rules(&[("p/package.xml", XML_OK), ("p/CMakeLists.txt", good)]).is_empty());
        // No ament_package(), and the test-only dependency required outside if(BUILD_TESTING).
        let bad = "project(p)\nfind_package(ament_cmake REQUIRED)\nfind_package(rclcpp REQUIRED)\nfind_package(ament_cmake_gtest REQUIRED)\n";
        assert_eq!(
            rules(&[("p/package.xml", XML_OK), ("p/CMakeLists.txt", bad)]),
            ["L014", "L015"]
        );
        // A package built by its parent's add_subdirectory is part of the parent.
        let parent = "project(top)
add_subdirectory(lib/inner)
ament_package()
";
        let inner_xml = "<package format=\"3\"><name>inner</name><buildtool_depend>ament_cmake</buildtool_depend></package>";
        assert!(
            rules(&[
                ("p/package.xml", XML_OK),
                ("p/CMakeLists.txt", parent),
                ("p/lib/inner/package.xml", inner_xml),
                (
                    "p/lib/inner/CMakeLists.txt",
                    "project(inner)
add_library(inner src/a.cpp)
"
                )
            ])
            .is_empty()
        );
        // Without REQUIRED configuration does not fail; an include may call ament_package().
        let soft = "project(p)\nfind_package(ament_cmake_gtest)\ninclude(cmake/common.cmake)\n";
        assert!(rules(&[("p/package.xml", XML_OK), ("p/CMakeLists.txt", soft)]).is_empty());
    }

    #[test]
    fn buildtool_dependency() {
        let cmake = "project(p)\nament_package()\n";
        let no_tool = "<package format=\"3\"><name>p</name><export><build_type>ament_cmake</build_type></export></package>";
        assert_eq!(
            rules(&[("p/package.xml", no_tool), ("p/CMakeLists.txt", cmake)]),
            ["L016"]
        );
        // ament_cmake_auto, a plain <depend> and a wrapper build tool count; an undeclared
        // build type is not checked.
        let dep = "<package format=\"3\"><name>p</name><depend>ament_cmake</depend><export><build_type>ament_cmake</build_type></export></package>";
        assert!(rules(&[("p/package.xml", dep), ("p/CMakeLists.txt", cmake)]).is_empty());
        let wrapper = "<package format=\"3\"><name>p</name><buildtool_depend>autoware_cmake</buildtool_depend><export><build_type>ament_cmake</build_type></export></package>";
        assert!(rules(&[("p/package.xml", wrapper), ("p/CMakeLists.txt", cmake)]).is_empty());
        let auto = "<package format=\"3\"><name>p</name><buildtool_depend>ament_cmake_auto</buildtool_depend><export><build_type>ament_cmake</build_type></export></package>";
        assert!(rules(&[("p/package.xml", auto), ("p/CMakeLists.txt", cmake)]).is_empty());
        let implicit = "<package format=\"3\"><name>p</name></package>";
        assert!(rules(&[("p/package.xml", implicit), ("p/CMakeLists.txt", cmake)]).is_empty());
    }

    #[test]
    fn python_package_index_marker() {
        let xml = "<package format=\"3\"><name>q</name><export><build_type>ament_python</build_type></export></package>";
        let indexed = "from setuptools import setup\npackage_name = 'q'\nsetup(name=package_name, packages=[package_name], data_files=[('share/ament_index/resource_index/packages', ['resource/' + package_name]), ('share/' + package_name, ['package.xml'])])\n";
        assert!(
            rules(&[
                ("q/package.xml", xml),
                ("q/setup.py", indexed),
                ("q/resource/q", "")
            ])
            .is_empty()
        );
        let missing = "from setuptools import setup\npackage_name = 'q'\nsetup(name=package_name, packages=[package_name], data_files=[('share/' + package_name, ['package.xml'])])\n";
        assert_eq!(
            rules(&[("q/package.xml", xml), ("q/setup.py", missing)]),
            ["L017"]
        );
    }

    #[test]
    fn packaging_checks() {
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\">\n  <name>p</name>\n  <depend>rclcpp</depend>\n</package>\n",
            ),
            (
                "p/CMakeLists.txt",
                "project(p)\nfind_package(rclcpp REQUIRED)\nfind_package(sensor_msgs REQUIRED)\nadd_executable(talker src/t.cpp)\nadd_executable(hidden src/h.cpp)\ninstall(TARGETS talker DESTINATION lib/${PROJECT_NAME})\nament_package()\n",
            ),
            (
                "p/launch/a.launch.xml",
                "<launch><node pkg=\"p\" exec=\"talkr\"/><node pkg=\"p\" exec=\"hidden\"/><node pkg=\"p\" exec=\"talker\"><param from=\"$(find-pkg-share p)/config/missing.yaml\"/></node></launch>",
            ),
            (
                "q/package.xml",
                "<package format=\"3\"><name>q</name><export><build_type>ament_python</build_type></export></package>",
            ),
            (
                "q/setup.py",
                "from setuptools import setup\nsetup(name='q', entry_points={'console_scripts': ['n = q.n:main']})\n",
            ),
            ("q/setup.cfg", "[metadata]\nname=q\n"),
        ]);
        let ids: Vec<&str> = d.iter().map(|x| x.rule).collect();
        assert_eq!(ids.iter().filter(|r| **r == "L001").count(), 2, "{d:#?}");
        assert!(
            d.iter()
                .any(|x| x.rule == "L002" && x.message.contains("sensor_msgs")),
            "{d:#?}"
        );
        assert!(ids.contains(&"L003"), "{d:#?}");
        assert!(ids.contains(&"L004"), "{d:#?}");
        assert!(ids.contains(&"L005"), "{d:#?}");
        let l002 = d.iter().find(|x| x.rule == "L002").unwrap();
        assert_eq!(
            l002.fix.as_ref().unwrap().edits[0].replacement,
            "  <depend>sensor_msgs</depend>\n"
        );
    }

    /// ROS 1 launch files inside `test/` (moveit2 chomp) do not need `test/` installed.
    #[test]
    fn test_and_ros1_launch_files_need_nothing_installed() {
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name></package>",
            ),
            (
                "p/CMakeLists.txt",
                "project(p)
ament_package()
",
            ),
            (
                "p/test/rrbot.launch",
                "<launch><node pkg=\"p\" exec=\"x\"/></launch>",
            ),
            (
                "p/test/chomp.test",
                "<launch><include file=\"$(find p)/test/rrbot.launch\"/></launch>",
            ),
        ]);
        assert!(d.iter().all(|x| x.rule != "L004"), "{d:#?}");
    }

    /// Components: loaded from a package that registers none (L001), registered in CMake
    /// without `RCLCPP_COMPONENTS_REGISTER_NODE` (L006), and a correct package (silent).
    #[test]
    fn component_registration() {
        let launch = |pkg: &str| {
            format!(
                "from launch import LaunchDescription\nfrom launch_ros.actions import ComposableNodeContainer\nfrom launch_ros.descriptions import ComposableNode\ndef generate_launch_description():\n    return LaunchDescription([ComposableNodeContainer(name='c', namespace='', package='rclcpp_components', executable='component_container', composable_node_descriptions=[ComposableNode(package='{pkg}', plugin='{pkg}::Talker', name='talker')])])\n"
            )
        };
        let pkg = |name: &str, cmake: &str, cpp: &str, l: &str| {
            vec![
                (
                    format!("{name}/package.xml"),
                    format!("<package format=\"3\"><name>{name}</name></package>"),
                ),
                (format!("{name}/CMakeLists.txt"), cmake.to_string()),
                (format!("{name}/src/talker.cpp"), cpp.to_string()),
                (format!("{name}/launch/a.launch.py"), l.to_string()),
            ]
        };
        let cpp = |ns: &str, with_macro: bool| {
            format!(
                "#include <rclcpp/rclcpp.hpp>\nnamespace {ns} {{ class Talker : public rclcpp::Node {{ public: explicit Talker(const rclcpp::NodeOptions & o) : Node(\"talker\", o) {{}} }}; }}\n{}",
                if with_macro {
                    format!(
                        "#include <rclcpp_components/register_node_macro.hpp>\nRCLCPP_COMPONENTS_REGISTER_NODE({ns}::Talker)\n"
                    )
                } else {
                    String::new()
                }
            )
        };
        let mut files = Vec::new();
        // a: no registration at all
        files.extend(pkg("a", "project(a)\nadd_library(a SHARED src/talker.cpp)\ninstall(TARGETS a DESTINATION lib)\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\n", &cpp("a", true), &launch("a")));
        // b: CMake registration, no macro
        files.extend(pkg("b", "project(b)\nadd_library(b SHARED src/talker.cpp)\nrclcpp_components_register_nodes(b \"b::Talker\")\ninstall(TARGETS b DESTINATION lib)\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\n", &cpp("b", false), &launch("b")));
        // c: correct
        files.extend(pkg("c", "project(c)\nadd_library(c SHARED src/talker.cpp)\nrclcpp_components_register_nodes(c \"c::Talker\")\ninstall(TARGETS c DESTINATION lib)\ninstall(DIRECTORY launch DESTINATION share/${PROJECT_NAME})\n", &cpp("c", true), &launch("c")));
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let d = analyze_files(&refs);
        let by = |rule: &str, pkg: &str| {
            d.iter()
                .filter(|x| x.rule == rule && x.message.contains(&format!("{pkg}::Talker")))
                .count()
        };
        assert_eq!(by("L001", "a"), 1, "{d:#?}");
        assert_eq!(by("L006", "b"), 1, "{d:#?}");
        assert_eq!(
            by("L001", "c") + by("L006", "c") + by("L001", "b") + by("L006", "a"),
            0,
            "{d:#?}"
        );
    }

    /// Interface packages: unlisted file and missing group (L007, L008); a correct one is silent.
    #[test]
    fn interface_packages() {
        let pkg = |name: &str, listed: &str, group: bool| {
            vec![
                (
                    format!("{name}/package.xml"),
                    format!(
                        "<package format=\"3\"><name>{name}</name>{}</package>",
                        if group {
                            "<member_of_group>rosidl_interface_packages</member_of_group>"
                        } else {
                            ""
                        }
                    ),
                ),
                (
                    format!("{name}/CMakeLists.txt"),
                    format!(
                        "project({name})\nfind_package(rosidl_default_generators REQUIRED)\nrosidl_generate_interfaces(${{PROJECT_NAME}} {listed} DEPENDENCIES std_msgs)\nament_package()\n"
                    ),
                ),
                (format!("{name}/msg/A.msg"), "int32 a\n".to_string()),
                (format!("{name}/msg/B.msg"), "int32 b\n".to_string()),
            ]
        };
        let mut f = pkg("bad", "\"msg/A.msg\" \"msg/C.msg\"", false);
        f.extend(pkg("good", "\"msg/A.msg\" \"msg/B.msg\"", true));
        let refs: Vec<(&str, &str)> = f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let d = analyze_files(&refs);
        let msgs: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "L007" || x.rule == "L008")
            .map(|x| x.message.as_str())
            .collect();
        assert!(
            msgs.iter().any(|m| m.contains("`msg/B.msg` is not listed")),
            "{msgs:#?}"
        );
        assert!(
            msgs.iter().any(|m| m.contains("lists `msg/C.msg`")),
            "{msgs:#?}"
        );
        assert!(
            msgs.iter()
                .any(|m| m.contains("package `bad` generates interfaces")),
            "{msgs:#?}"
        );
        assert!(msgs.iter().all(|m| !m.contains("good")), "{msgs:#?}");
    }

    /// L009 (needs a distribution) and L010 on one workspace.
    #[test]
    fn rosdep_keys_and_uninstalled_component_library() {
        let dir = tempfile::tempdir().unwrap();
        let w = |r: &str, t: &str| {
            let p = dir.path().join(r);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        };
        w(
            "c/package.xml",
            "<package format=\"3\"><name>c</name><depend>rclcpp</depend><depend>rclcpp_componets</depend><depend>my_private_driver</depend></package>",
        );
        w(
            "c/CMakeLists.txt",
            "project(c)\nadd_library(talker SHARED src/t.cpp)\nadd_library(listener SHARED src/l.cpp)\nrclcpp_components_register_nodes(talker \"c::Talker\")\nrclcpp_components_register_nodes(listener \"c::Listener\")\ninstall(TARGETS listener ARCHIVE DESTINATION lib LIBRARY DESTINATION lib)\n",
        );
        let opts = crate::engine::Options {
            distro: Some("jazzy".into()),
            ..Default::default()
        };
        let d = crate::engine::analyze(dir.path(), &crate::config::Config::default(), &opts)
            .diagnostics;
        let l009: Vec<_> = d.iter().filter(|x| x.rule == "L009").collect();
        assert_eq!(l009.len(), 2, "{l009:#?}");
        assert!(
            l009.iter().any(|x| x.message.contains("rclcpp_componets")
                && x.severity == crate::rules::Severity::Warning
                && x.help
                    .as_deref()
                    .is_some_and(|h| h.contains("rclcpp_components"))),
            "{l009:#?}"
        );
        assert!(
            l009.iter().any(|x| x.message.contains("my_private_driver")
                && x.severity == crate::rules::Severity::Info),
            "{l009:#?}"
        );
        let l010: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "L010")
            .map(|x| x.message.as_str())
            .collect();
        assert!(l010.len() == 1 && l010[0].contains("`talker`"), "{l010:#?}");
        // Without a known distribution, rosdep keys are not checked.
        let none = crate::engine::analyze(
            dir.path(),
            &crate::config::Config::default(),
            &Default::default(),
        )
        .diagnostics;
        assert!(none.iter().all(|x| x.rule != "L009"), "{none:#?}");
    }

    #[test]
    fn install_sources_must_exist() {
        let cmake = "cmake_minimum_required(VERSION 3.8)\nproject(p)\nfind_package(ament_cmake REQUIRED)\ninstall(FILES config/params.yaml config/gone.yaml DESTINATION share/${PROJECT_NAME}/config)\ninstall(PROGRAMS scripts/tool.py DESTINATION lib/${PROJECT_NAME})\ninstall(DIRECTORY launch maps DESTINATION share/${PROJECT_NAME})\ninstall(FILES include/p/a.h TYPE INCLUDE)\ninstall(FILES win/extra.dll DESTINATION bin OPTIONAL)\ninstall(FILES ${CMAKE_CURRENT_BINARY_DIR}/generated.yaml DESTINATION share/${PROJECT_NAME})\ninstall(FILES ${UNKNOWN_DIR}/x.yaml DESTINATION share/${PROJECT_NAME})\nament_package()\n";
        let d = analyze_files(&[
            (
                "p/package.xml",
                "<package format=\"3\"><name>p</name><export><build_type>ament_cmake</build_type></export></package>",
            ),
            ("p/CMakeLists.txt", cmake),
            ("p/config/params.yaml", "p:\n  ros__parameters:\n    a: 1\n"),
            ("p/launch/a.launch.xml", "<launch/>"),
            ("p/include/p/a.h", "#pragma once\n"),
        ]);
        let mut l011: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "L011")
            .map(|x| x.message.as_str())
            .collect();
        l011.sort();
        assert_eq!(l011.len(), 3, "{l011:#?}");
        for missing in ["`config/gone.yaml`", "`maps`", "`scripts/tool.py`"] {
            assert!(
                l011.iter().any(|m| m.contains(missing)),
                "{missing}: {l011:#?}"
            );
        }
    }

    /// mavros_px4_events: `vendor/libevents` is a git submodule that this checkout did not
    /// initialise (an empty directory); its files are not missing from the repository.
    #[test]
    fn uninitialised_submodules_are_not_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("p");
        std::fs::create_dir_all(p.join("vendor/libevents")).unwrap();
        std::fs::write(p.join("package.xml"), "<package format=\"3\"><name>p</name><export><build_type>ament_cmake</build_type></export></package>").unwrap();
        std::fs::write(p.join("CMakeLists.txt"), "project(p)\nfind_package(ament_cmake REQUIRED)\ninstall(FILES vendor/libevents/LICENSE.md DESTINATION share/${PROJECT_NAME})\nament_package()\n").unwrap();
        let d = crate::engine::analyze(
            dir.path(),
            &crate::config::Config::default(),
            &Default::default(),
        )
        .diagnostics;
        assert!(d.iter().all(|x| x.rule != "L011"), "{d:#?}");
    }

    #[test]
    fn python_subpackages_must_be_listed() {
        let pkg = "<package format=\"3\"><name>py</name><export><build_type>ament_python</build_type></export></package>";
        let by_hand = "from setuptools import setup\npackage_name = 'py'\nsetup(name=package_name, packages=[package_name])\n";
        let found = "from setuptools import setup, find_packages\nsetup(name='py', packages=find_packages(exclude=['test']))\n";
        let tree: &[(&str, &str)] = &[
            ("py/py/__init__.py", ""),
            ("py/py/core/__init__.py", ""),
            ("py/py/core/deep/__init__.py", ""),
            ("py/py/data/readme.txt", "not a package"),
            ("py/py/test/__init__.py", ""),
        ];
        let mut files = vec![("py/package.xml", pkg), ("py/setup.py", by_hand)];
        files.extend_from_slice(tree);
        let d = analyze_files(&files);
        let l012: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "L012")
            .map(|x| x.message.as_str())
            .collect();
        assert_eq!(l012.len(), 1, "{d:#?}");
        assert!(
            l012[0].contains("`py.core`")
                && l012[0].contains("`py.core.deep`")
                && !l012[0].contains("test"),
            "{l012:#?}"
        );
        let mut files = vec![("py/package.xml", pkg), ("py/setup.py", found)];
        files.extend_from_slice(tree);
        assert!(analyze_files(&files).iter().all(|x| x.rule != "L012"));
    }
}
