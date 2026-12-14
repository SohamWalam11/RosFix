//! TF agent: the transform tree a launch graph builds.
//!
//! Frames come from the robot description (URDF joints: parent → child) and from
//! `static_transform_publisher` nodes. Frames that nodes publish from code at runtime are
//! not visible statically, so this agent only reports what is certain:
//! - F001 a frame with two different parents (tf2 rejects or flips between them);
//! - F002 a `static_transform_publisher` whose arguments it cannot accept (exits at startup);
//! - F003 a frame the node looks up starting with `/` (tf2 rejects it in lookups);
//! - F004 a frame parameter that is a near-typo of a known frame.

use super::{Agent, Context, value_span};
use crate::catalog::{NAV2_FRAME_PARAMS, WORLD_FRAMES};
use crate::diag::{Diagnostic, Fix, FixSafety, TextEdit};
use crate::facts::ParamValue;
use crate::resolve::{NodeInstance, RootGraph};
use crate::source::Loc;
use crate::util::closest;
use std::collections::{BTreeMap, BTreeSet};

pub struct TfAgent;

/// Top-level comma-separated arguments of the call whose `(` is at `open`; None when the
/// parentheses do not close.
fn call_args(text: &str, open: usize) -> Option<(Vec<&str>, usize)> {
    let b = text.as_bytes();
    let (mut depth, mut start, mut args) = (0i32, open + 1, Vec::new());
    for (i, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    let a = text[start..i].trim();
                    if !a.is_empty() {
                        args.push(a);
                    }
                    return Some((args, i + 1));
                }
            }
            b',' if depth == 1 => {
                args.push(text[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    None
}

/// F008: `lookupTransform(target, source, now())` without a timeout. The newest transform
/// is always older than "now", so the lookup fails with "Lookup would require extrapolation
/// into the future" unless it waits. Not reported when the function first checks
/// `canTransform` / `waitForTransform`.
fn lookups_at_now(cx: &Context, out: &mut Vec<Diagnostic>) {
    let mut files: Vec<&crate::source::FileId> = cx.ix.code.keys().collect();
    files.sort();
    for &f in files {
        let file = cx.ix.file(f);
        if cx.config.is_test_path(&file.rel_path) {
            continue;
        }
        let facts = &cx.ix.code[&f];
        let text = &file.text;
        for name in ["lookupTransform(", "lookup_transform("] {
            for (i, _) in text.match_indices(name) {
                let open = i + name.len() - 1;
                let Some((args, end)) = call_args(text, open) else {
                    continue;
                };
                if args.len() != 3 || !args[2].contains("now()") {
                    continue;
                }
                let guarded = super::code::enclosing(facts, i).is_some_and(|fi| {
                    let body = super::code::slice(text, (fi.start, fi.end));
                    [
                        "canTransform",
                        "can_transform",
                        "waitForTransform",
                        "wait_for_transform",
                    ]
                    .iter()
                    .any(|g| body.contains(g))
                });
                if guarded {
                    continue;
                }
                out.push(
                    Diagnostic::new("F008", Loc::new(f, i, end), format!("transform lookup at `{}` without a timeout: the newest transform is always older than now, so this fails with \"Lookup would require extrapolation into the future\"", args[2]))
                        .help("Pass a timeout (C++ `tf2::durationFromSec(0.1)`, Python `timeout=Duration(seconds=0.1)`), or look up the latest transform with `tf2::TimePointZero` / `rclpy.time.Time()`."),
                );
            }
        }
    }
}

/// F007: a tf2 TransformListener created inside a callback (each call starts with an empty
/// buffer, so lookups report "frame does not exist") or kept only in a local of a function
/// that returns (C++: the listener and its subscription are destroyed).
fn listener_lifetime(cx: &Context, out: &mut Vec<Diagnostic>) {
    let mut files: Vec<&crate::source::FileId> = cx.ix.code.keys().collect();
    files.sort();
    for &f in files {
        let file = cx.ix.file(f);
        if cx.config.is_test_path(&file.rel_path) {
            continue;
        }
        let facts = &cx.ix.code[&f];
        let text = &file.text;
        let python = file.rel_path.ends_with(".py");
        let callbacks: Vec<(usize, usize)> = facts
            .nodes
            .iter()
            .flat_map(|n| super::code::repeating_callback_ranges(text, facts, n))
            .collect();
        for (i, _) in text.match_indices("TransformListener") {
            // The identifier itself, not part of another (`makeTransformListener`).
            if text[..i]
                .chars()
                .last()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                continue;
            }
            // Constructions only: `TransformListener(` / `<…TransformListener>(` / `TransformListener x(`.
            let after = &text[i + "TransformListener".len()..];
            let construct =
                after.starts_with('(') || after.starts_with(">(") || after.starts_with(">{");
            let local_obj = !python && {
                let a = after.trim_start();
                a.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .is_some_and(|w| !w.is_empty())
                    && a[a
                        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .unwrap_or(a.len())..]
                        .trim_start()
                        .starts_with(['(', '{'])
                    && !text[..i].trim_end().ends_with("::")
            };
            if !construct && !local_obj {
                continue;
            }
            if callbacks.iter().any(|(s, e)| *s <= i && i < *e) {
                out.push(Diagnostic::new("F007", Loc::new(f, i, i + "TransformListener".len()), "a tf2 TransformListener is created inside a callback, so every call starts with an empty buffer and lookups fail with \"frame does not exist\"")
                    .help("Create the Buffer and TransformListener once, in the constructor, and keep them as members."));
                continue;
            }
            if python {
                continue;
            }
            let Some(fi) = super::code::enclosing(facts, i) else {
                continue;
            };
            // The statement: from the previous `;`, `{` or `}` to the next `;`.
            let st_start = text[..i].rfind([';', '{', '}']).map_or(0, |p| p + 1);
            let st_end = text[i..].find(';').map_or(text.len(), |p| i + p);
            let stmt = text[st_start..st_end].trim();
            let var = if local_obj {
                let a = after.trim_start();
                a.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .next()
                    .map(str::to_string)
            } else if let Some((lhs, _)) = stmt.split_once('=') {
                let lhs = lhs.trim();
                (lhs.starts_with("auto ")
                    || lhs.contains("shared_ptr")
                    || lhs.contains("unique_ptr"))
                .then(|| {
                    lhs.rsplit(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .next()
                        .unwrap_or("")
                        .to_string()
                })
            } else {
                None
            };
            let Some(var) = var.filter(|v| !v.is_empty()) else {
                continue;
            };
            let rest = super::code::slice(text, (st_end, fi.end));
            let used = rest.match_indices(var.as_str()).any(|(j, _)| {
                let b = rest.as_bytes();
                let ok = |c: u8| !(c.is_ascii_alphanumeric() || c == b'_');
                (j == 0 || ok(b[j - 1])) && (j + var.len() >= b.len() || ok(b[j + var.len()]))
            });
            // Waiting, or looking up transforms itself (outside callbacks, which run later):
            // the local listener then serves this function.
            let looks_up = ["ookupTransform", "anTransform"].iter().any(|w| {
                rest.match_indices(w).any(|(j, _)| {
                    let at = st_end + j;
                    !callbacks.iter().any(|(s, e)| *s <= at && at < *e)
                })
            });
            let keeps_running = looks_up
                || ["spin", "while", "sleep", "wait", "join("]
                    .iter()
                    .any(|w| rest.contains(w));
            if used || keeps_running || fi.name == "main" {
                continue;
            }
            out.push(Diagnostic::new("F007", Loc::new(f, st_start + (text[st_start..st_end].len() - text[st_start..st_end].trim_start().len()), st_end), format!("the TransformListener `{var}` is a local of `{}`, so it is destroyed when the function returns and its buffer stops receiving transforms", fi.name))
                .help("Keep the listener as a member next to its Buffer (e.g. `tf_listener_ = std::make_shared<tf2_ros::TransformListener>(*tf_buffer_);`)."));
        }
    }
}

fn is_ekf(n: &NodeInstance) -> bool {
    n.pkg.as_deref() == Some("robot_localization")
        && matches!(n.exec.as_deref(), Some("ekf_node" | "ukf_node"))
}

/// A node parameter as text / bool, or the node's default when it is not set.
fn str_param(n: &NodeInstance, name: &str, default: &str) -> Option<String> {
    match n.param(name).map(|p| p.value.as_ref()) {
        None => Some(default.to_string()),
        Some(Some(ParamValue::Str(s))) => Some(s.clone()),
        Some(_) => None,
    }
}

fn bool_param(n: &NodeInstance, name: &str, default: bool) -> Option<bool> {
    match n.param(name) {
        None => Some(default),
        Some(p) => p.value.as_ref().and_then(ParamValue::as_bool),
    }
}

/// F006: robot_localization and a diff_drive_controller both broadcast `odom → base_link`.
/// Both do it by default (`publish_tf`, `enable_odom_tf`); tf2 then gets two sources for
/// one transform and the robot's pose jumps between them. Only for launch graphs whose
/// parameter sources are all known, and controller managers in the root namespace (frame
/// prefixes apply elsewhere).
fn duplicate_odom_tf(cx: &Context, out: &mut Vec<Diagnostic>) {
    use super::control::{controllers, is_manager, is_spawner, param_files_of, parse_spawner};
    let mut seen = BTreeSet::new();
    for root in &cx.graph.roots {
        let spawned: BTreeSet<String> = root
            .nodes
            .iter()
            .filter(|n| is_spawner(n) && !n.conditional)
            .filter_map(parse_spawner)
            .flat_map(|s| s.names)
            .collect();
        for ekf in root
            .nodes
            .iter()
            .filter(|n| is_ekf(n) && !n.conditional && n.param_sources_complete)
        {
            let (Some(true), Some(odom), Some(base)) = (
                bool_param(ekf, "publish_tf", true),
                str_param(ekf, "odom_frame", "odom"),
                str_param(ekf, "base_link_frame", "base_link"),
            ) else {
                continue;
            };
            if str_param(ekf, "world_frame", &odom).as_deref() != Some(odom.as_str()) {
                continue;
            }
            for m in root
                .nodes
                .iter()
                .filter(|n| is_manager(n) && n.namespace == "/")
            {
                let Some(files) = param_files_of(cx, m) else {
                    continue;
                };
                for pf in files.iter().filter_map(|f| cx.ix.param_files.get(f)) {
                    for c in controllers(pf) {
                        let diff =
                            c.ty.as_ref()
                                .is_some_and(|(t, _, _)| t.contains("DiffDriveController"));
                        let Some(sec) = c.section else { continue };
                        if !diff || !spawned.contains(&c.name) {
                            continue;
                        }
                        let get =
                            |k: &str| sec.params.iter().find(|e| e.name == k).map(|e| &e.value);
                        let enabled = get("enable_odom_tf").map_or(Some(true), ParamValue::as_bool);
                        let s = |k: &str, d: &str| match get(k) {
                            None => Some(d.to_string()),
                            Some(ParamValue::Str(v)) => Some(v.clone()),
                            Some(_) => None,
                        };
                        if enabled != Some(true)
                            || s("odom_frame_id", "odom").as_deref() != Some(odom.as_str())
                            || s("base_frame_id", "base_link").as_deref() != Some(base.as_str())
                        {
                            continue;
                        }
                        if !seen.insert(ekf.decl.loc) {
                            continue;
                        }
                        out.push(
                            Diagnostic::new("F006", ekf.decl.loc, format!("`{}` and controller `{}` both broadcast `{odom}` → `{base}` (robot_localization `publish_tf` and diff_drive_controller `enable_odom_tf` default to true); tf2 gets two sources for one transform and the robot's pose jumps between them", ekf.display_name(), c.name))
                                .related(sec.key_loc, format!("`{}` publishes the same transform", c.name))
                                .help(format!("Set `enable_odom_tf: false` for `{}` when the filter fuses its odometry (or `publish_tf: false` on the filter).", c.name)),
                        );
                    }
                }
            }
        }
    }
}

const STP: &str = "static_transform_publisher";

/// Flags of the ROS 2 (Foxy+) `static_transform_publisher`; each takes a value.
const STP_FLAGS: &[&str] = &[
    "--x",
    "--y",
    "--z",
    "--roll",
    "--pitch",
    "--yaw",
    "--qx",
    "--qy",
    "--qz",
    "--qw",
    "--frame-id",
    "--child-frame-id",
];

/// Parameters naming a frame the node *looks up* in tf (Nav2, robot_localization, common
/// conventions). tf2 strips a leading `/` from transforms it receives, but rejects it in
/// lookups, so only these are reported by F003. Publisher-side ids (`frame_id`,
/// `child_frame_id`, static transform arguments) work with a slash.
const LOOKUP_FRAME_PARAMS: &[&str] = &[
    "global_frame",
    "robot_base_frame",
    "base_frame_id",
    "odom_frame_id",
    "global_frame_id",
    "base_frame",
    "odom_frame",
    "map_frame",
    "world_frame",
    "base_link_frame",
    "target_frame",
    "fixed_frame",
];

/// Parameter names that hold a frame id: `frame_id`, `*_frame`, `*_frame_id`.
fn is_frame_param(name: &str) -> bool {
    let base = name.rsplit('.').next().unwrap_or(name);
    base == "frame_id" || base.ends_with("_frame") || base.ends_with("_frame_id")
}

enum StpArgs {
    /// (parent, child)
    Ok(String, String),
    Invalid(String),
    /// Unresolved or unrecognised arguments: say nothing.
    Unknown,
}

fn parse_stp(n: &NodeInstance) -> StpArgs {
    let mut args = Vec::new();
    for a in &n.arguments {
        let Some(a) = a else { return StpArgs::Unknown };
        if a == "--ros-args" {
            break;
        }
        // One element per argument: XML `args="a b"` is split by the extractor; a Python
        // list element such as `"-r ~/cmd_vel:=/cmd_vel"` is one value.
        args.push(a.clone());
    }
    if args.iter().any(|a| a.starts_with("--")) {
        let (mut parent, mut child) = (None, None);
        let mut i = 0;
        while i < args.len() {
            let flag = args[i].as_str();
            if !STP_FLAGS.contains(&flag) {
                return StpArgs::Unknown; // e.g. extra ros arguments: not ours to judge
            }
            let Some(v) = args.get(i + 1) else {
                return StpArgs::Invalid(format!("`{flag}` has no value"));
            };
            match flag {
                "--frame-id" => parent = Some(v.clone()),
                "--child-frame-id" => child = Some(v.clone()),
                _ if v.parse::<f64>().is_err() => {
                    return StpArgs::Invalid(format!("`{flag} {v}` is not a number"));
                }
                _ => {}
            }
            i += 2;
        }
        return match (parent, child) {
            (Some(p), Some(c)) => StpArgs::Ok(p, c),
            _ => StpArgs::Invalid("both `--frame-id` and `--child-frame-id` are required".into()),
        };
    }
    // Deprecated positional form: x y z yaw pitch roll parent child | x y z qx qy qz qw parent child.
    let nums = args.iter().take_while(|a| a.parse::<f64>().is_ok()).count();
    let rest = args.len() - nums;
    if (nums == 6 || nums == 7) && rest == 2 {
        StpArgs::Ok(args[nums].clone(), args[nums + 1].clone())
    } else if args.is_empty() {
        StpArgs::Invalid("no frames given".into())
    } else {
        StpArgs::Invalid(format!(
            "{} argument(s); expected 6 or 7 numbers followed by the parent and child frame, or the `--frame-id`/`--child-frame-id` flags",
            args.len()
        ))
    }
}

/// The parent of each child frame, with where the edge comes from.
struct Edge {
    parent: String,
    loc: Loc,
    what: String,
}

impl Agent for TfAgent {
    fn id(&self) -> &'static str {
        "tf"
    }
    fn title(&self) -> &'static str {
        "TF frames"
    }
    fn inputs(&self) -> &'static [crate::workspace::FileKind] {
        use crate::workspace::FileKind as K;
        // The launch graph plus robot descriptions.
        &[
            K::Manifest,
            K::CMakeLists,
            K::SetupPy,
            K::SetupCfg,
            K::LaunchPy,
            K::LaunchXml,
            K::LaunchYaml,
            K::ParamYaml,
            K::Cpp,
            K::Python,
            K::Other,
            K::Urdf,
        ]
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.graph.instances().any(|(_, _, n)| {
            n.exec.as_deref() == Some(STP)
                || is_ekf(n)
                || n.params.iter().any(|p| is_frame_param(&p.name))
        }) || cx.ix.code.keys().any(|f| {
            let t = &cx.ix.file(*f).text;
            t.contains("TransformListener")
                || t.contains("ookup_transform")
                || t.contains("ookupTransform")
        })
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        duplicate_odom_tf(cx, out);
        listener_lifetime(cx, out);
        lookups_at_now(cx, out);
        // URDF edges only when the robot is unambiguous: exactly one fully-evaluated model.
        let robot = match cx.ix.robots.as_slice() {
            [r] if !r.partial => Some(r),
            _ => None,
        };
        let urdf_links: BTreeSet<String> = cx
            .ix
            .robots
            .iter()
            .flat_map(|r| r.links.iter().cloned())
            .collect();
        let urdf_lenient = cx.ix.robots.iter().any(|r| r.partial);
        for root in &cx.graph.roots {
            check_root(cx, root, robot, &urdf_links, urdf_lenient, out);
        }
    }
}

/// F005: follows each frame's parent chain; a chain that comes back to a frame on it is a
/// cycle. Each cycle is reported once, at the edge of its alphabetically first frame.
fn report_cycles(parents: &BTreeMap<String, Edge>, out: &mut Vec<Diagnostic>) {
    let mut reported: BTreeSet<String> = BTreeSet::new();
    for start in parents.keys() {
        let mut path: Vec<&str> = vec![start];
        let mut cur = start.as_str();
        while let Some(e) = parents.get(cur) {
            let p = e.parent.as_str();
            if let Some(i) = path.iter().position(|f| *f == p) {
                let cycle: Vec<&str> = path[i..].to_vec();
                let first = *cycle.iter().min().expect("non-empty");
                if reported.insert(first.to_string()) {
                    let edge = &parents[first];
                    let ring = if cycle.len() == 1 {
                        format!("`{first}` is its own parent")
                    } else {
                        let mut names: Vec<&str> = cycle.iter().rev().copied().collect();
                        names.push(names[0]);
                        names
                            .iter()
                            .map(|n| format!("`{n}`"))
                            .collect::<Vec<_>>()
                            .join(" -> ")
                    };
                    let mut d = Diagnostic::new(
                        "F005",
                        edge.loc,
                        format!(
                            "the transform tree has a cycle: {ring}; tf2 lookups across it fail"
                        ),
                    );
                    for f in cycle.iter().filter(|f| **f != first) {
                        d = d.related(
                            parents[*f].loc,
                            format!(
                                "`{f}` gets parent `{}` from {}",
                                parents[*f].parent, parents[*f].what
                            ),
                        );
                    }
                    out.push(d);
                }
                break;
            }
            path.push(p);
            cur = p;
        }
    }
}

fn check_root(
    cx: &Context,
    root: &RootGraph,
    robot: Option<&crate::facts::RobotModel>,
    urdf_links: &BTreeSet<String>,
    urdf_lenient: bool,
    out: &mut Vec<Diagnostic>,
) {
    let mut parents: BTreeMap<String, Edge> = BTreeMap::new();
    let mut known: BTreeSet<String> = WORLD_FRAMES.iter().map(|s| s.to_string()).collect();
    known.extend(urdf_links.iter().cloned());
    let has_rsp = root
        .nodes
        .iter()
        .any(|n| n.exec.as_deref() == Some("robot_state_publisher"));
    if let (Some(r), true) = (robot, has_rsp) {
        for j in &r.joints {
            if let (Some(p), Some(c)) = (&j.parent, &j.child) {
                parents.insert(
                    c.clone(),
                    Edge {
                        parent: p.clone(),
                        loc: j.loc,
                        what: format!("URDF joint `{}`", j.name),
                    },
                );
            }
        }
    }
    for n in root
        .nodes
        .iter()
        .filter(|n| !n.conditional && n.exec.as_deref() == Some(STP))
    {
        match parse_stp(n) {
            StpArgs::Unknown => {}
            StpArgs::Invalid(why) => out.push(
                Diagnostic::new("F002", n.decl.loc, format!("`static_transform_publisher` cannot use these arguments: {why}; the node exits at startup"))
                    .help("Use `--x 0 --y 0 --z 0 --roll 0 --pitch 0 --yaw 0 --frame-id <parent> --child-frame-id <child>`."),
            ),
            StpArgs::Ok(p, c) => {
                // A leading slash is fine here: tf2 strips it from published transforms.
                for f in [&p, &c] {
                    known.insert(f.trim_start_matches('/').to_string());
                }
                let (p, c) = (p.trim_start_matches('/').to_string(), c.trim_start_matches('/').to_string());
                match parents.get(&c) {
                    Some(e) if e.parent != p => out.push(
                        Diagnostic::new(
                            "F001",
                            n.decl.loc,
                            format!("frame `{c}` gets a second parent: `{p}` here, `{}` from {}; a tf frame can have only one parent", e.parent, e.what),
                        )
                        .related(e.loc, "first parent"),
                    ),
                    Some(_) => {}
                    None => {
                        parents.insert(c, Edge { parent: p, loc: n.decl.loc, what: format!("`{}`", n.display_name()) });
                    }
                }
            }
        }
    }
    report_cycles(&parents, out);
    // Frame parameters of every node.
    for n in &root.nodes {
        // N003 already checks the frame parameters of Nav2 servers.
        let leaf = n
            .name
            .as_deref()
            .or(n.fq_name.as_deref())
            .map(|s| s.rsplit('/').next().unwrap_or(s));
        let nav2_node = leaf.is_some_and(|l| super::nav2::NAV2_NODES.contains(&l));
        for b in n.params.iter().filter(|b| is_frame_param(&b.name)) {
            let Some(ParamValue::Str(v)) = &b.value else {
                continue;
            };
            if v.contains("${") || v.contains("$(") || v.is_empty() {
                continue;
            }
            let base = b.name.rsplit('.').next().unwrap_or(&b.name);
            if v.starts_with('/') {
                if LOOKUP_FRAME_PARAMS.contains(&base) {
                    out.push(slash(v, b.value_loc, value_span(cx.ix, b.value_loc, v)));
                }
                continue;
            }
            if (nav2_node && NAV2_FRAME_PARAMS.contains(&base))
                || urdf_lenient
                || urdf_links.is_empty()
                || known.contains(v.as_str())
                || v.contains('/')
            {
                continue;
            }
            if let Some(c) = closest(v, known.iter().map(|s| s.as_str())) {
                let mut d = Diagnostic::new(
                    "F004",
                    b.value_loc,
                    format!("`{}` = `{v}` is not a known frame; did you mean `{c}`?", b.name),
                )
                .help("tf lookups with an unknown frame fail at runtime. Known frames come from the robot description and static transforms.");
                if let Some(span) = value_span(cx.ix, b.value_loc, v) {
                    d = d.repair(span, v.clone(), known.iter().cloned().collect());
                }
                out.push(d);
            }
        }
    }
}

fn slash(frame: &str, loc: Loc, span: Option<Loc>) -> Diagnostic {
    let fixed = frame.trim_start_matches('/').to_string();
    let mut d = Diagnostic::new("F003", loc, format!("lookup frame `{frame}` starts with `/`; tf2 in ROS 2 rejects such ids in lookups, so they fail"))
        .help(format!("Write `{fixed}`."));
    if let Some(span) = span {
        d = d.fix(Fix {
            description: format!("Use `{fixed}`"),
            safety: FixSafety::Safe,
            edits: vec![TextEdit {
                file: span.file,
                start: span.start,
                end: span.end,
                replacement: fixed,
            }],
        });
    }
    d
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    const PKG: (&str, &str) = (
        "p/package.xml",
        "<package format=\"3\"><name>p</name></package>",
    );
    const URDF: (&str, &str) = (
        "p/urdf/r.urdf",
        "<robot name=\"r\"><link name=\"base_link\"/><link name=\"laser\"/><joint name=\"j\" type=\"fixed\"><parent link=\"base_link\"/><child link=\"laser\"/></joint></robot>",
    );

    #[test]
    fn frame_checks() {
        let launch = "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        Node(package='robot_state_publisher', executable='robot_state_publisher'),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'odom', '--child-frame-id', 'laser']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['0', '0', '0', 'map', 'odom']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--x', '1', '--frame-id', '/map', '--child-frame-id', 'world2']),\n        Node(package='x', executable='y', parameters=[{'frame_id': 'base_lnk', 'odom_frame_id': '/odom'}]),\n    ])\n";
        let d = analyze_files(&[PKG, URDF, ("p/launch/a.launch.py", launch)]);
        let ids: Vec<&str> = d.iter().map(|x| x.rule).collect();
        assert!(
            d.iter()
                .any(|x| x.rule == "F001" && x.message.contains("`laser`")),
            "{d:#?}"
        );
        assert!(ids.contains(&"F002"), "{d:#?}");
        // Only the lookup frame `odom_frame_id`; the static transform's `/map` is fine.
        assert_eq!(ids.iter().filter(|r| **r == "F003").count(), 1, "{d:#?}");
        let f004 = d.iter().find(|x| x.rule == "F004").expect("F004");
        assert!(f004.message.contains("base_link"), "{}", f004.message);
    }

    #[test]
    fn cycles() {
        let launch = "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'camera_link', '--child-frame-id', 'camera_rgb_frame']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'camera_rgb_frame', '--child-frame-id', 'camera_optical']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'camera_optical', '--child-frame-id', 'camera_link']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'base_link', '--child-frame-id', 'base_link']),\n    ])\n";
        let d = analyze_files(&[PKG, ("p/launch/a.launch.py", launch)]);
        let f005: Vec<&str> = d
            .iter()
            .filter(|x| x.rule == "F005")
            .map(|x| x.message.as_str())
            .collect();
        assert_eq!(f005.len(), 2, "{f005:#?}");
        assert!(
            f005.iter()
                .any(|m| m.contains("`base_link` is its own parent")),
            "{f005:#?}"
        );
        assert!(
            f005.iter().any(|m| m.contains("`camera_link`")
                && m.contains("`camera_optical`")
                && m.contains("`camera_rgb_frame`")),
            "{f005:#?}"
        );
    }

    #[test]
    fn valid_transforms_are_silent() {
        let launch = "from launch import LaunchDescription\nfrom launch_ros.actions import Node\ndef generate_launch_description():\n    return LaunchDescription([\n        Node(package='robot_state_publisher', executable='robot_state_publisher'),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['0', '0', '0', '0', '0', '0', 'map', 'odom']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'base_link', '--child-frame-id', 'laser']),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', 'a', '--child-frame-id', 'b', '--ros-args', '--log-level', 'warn']),\n        Node(package='x', executable='y', parameters=[{'frame_id': 'laser', 'base_frame': 'base_link'}]),\n        Node(package='tf2_ros', executable='static_transform_publisher', arguments=['--frame-id', '/world', '--child-frame-id', '/base_link']),\n        Node(package='x', executable='cam', parameters=[{'frame_id': '/laser', 'child_frame_id': '/laser2'}]),\n    ])\n";
        let d = analyze_files(&[PKG, URDF, ("p/launch/a.launch.py", launch)]);
        assert!(d.iter().all(|x| !x.rule.starts_with('F')), "{d:#?}");
    }
}
