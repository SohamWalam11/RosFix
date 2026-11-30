//! Interface agent: `.msg` / `.srv` / `.action` files that rosidl rejects.
//!
//! rosidl_adapter parses every interface file at CMake configure time and stops the build of
//! the package at the first error, after colcon has already built its dependencies. These
//! checks follow `rosidl_adapter/parser.py` (jazzy):
//!
//! - I001 a field, constant or type name does not match rosidl's patterns (ROS 1 accepted
//!   `camelCase` fields and lowercase type names; ROS 2 does not);
//! - I002 the file's structure is invalid: a `.srv` without exactly one `---` line or an
//!   `.action` without exactly two, a line with a type but no name, a field or constant
//!   defined twice, a constant of a non-primitive type, or a type without a package that
//!   is not an interface of the same package (ROS 1's bare `Header`).
//!
//! Only files that `rosidl_generate_interfaces` lists are checked (all of them when the list
//! uses variables rosfix cannot expand); catkin (ROS 1 only) packages are skipped.

use super::{Agent, Context};
use crate::diag::{Diagnostic, Fix, FixSafety, TextEdit};
use crate::source::{FileId, Loc};
use crate::workspace::FileKind;
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub struct InterfaceAgent;

const PRIMITIVE: &[&str] = &[
    "bool", "byte", "char", "float32", "float64", "int8", "uint8", "int16", "uint16", "int32",
    "uint32", "int64", "uint64", "string", "wstring", "duration", "time",
];

fn field_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // `(?!.*__)(?!.*_$)[a-z][a-z0-9_]*`, without look-around.
    R.get_or_init(|| Regex::new(r"^[a-z](?:[a-z0-9]|_[a-z0-9])*$").unwrap())
}

fn type_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Z][A-Za-z0-9]*$").unwrap())
}

fn constant_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^[A-Z](?:[A-Z0-9_]?[A-Z0-9]+)*$").unwrap())
}

/// `myField` / `MyField` / `my__field_` → `my_field`.
fn snake(name: &str) -> String {
    let mut s = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 && !s.ends_with('_') {
                s.push('_');
            }
            s.push(c.to_ascii_lowercase());
        } else if !(c == '_' && s.ends_with('_')) {
            s.push(c);
        }
    }
    s.trim_matches('_').to_string()
}

/// `int32[<=5]` / `string<=10` / `pkg/msg/T[]` → the element type without bounds.
fn base_type(t: &str) -> &str {
    let t = t.split('[').next().unwrap_or(t);
    t.split("<=").next().unwrap_or(t)
}

impl Agent for InterfaceAgent {
    fn id(&self) -> &'static str {
        "interfaces"
    }
    fn title(&self) -> &'static str {
        "Interface definitions (.msg/.srv/.action)"
    }
    fn inputs(&self) -> &'static [FileKind] {
        &[FileKind::Interface, FileKind::Manifest]
    }
    fn relevant(&self, cx: &Context) -> bool {
        cx.ix.kinds.contains(&FileKind::Interface)
    }
    fn run(&self, cx: &Context, out: &mut Vec<Diagnostic>) {
        for f in 0..cx.ix.kinds.len() {
            if cx.ix.kinds[f] != FileKind::Interface || cx.ix.external_files.contains(&f) {
                continue;
            }
            let Some(pkg) = cx.ix.package_of(f) else {
                continue;
            };
            if super::ros1::is_ros1_package(pkg) {
                continue;
            }
            let prefix = if pkg.dir.is_empty() {
                String::new()
            } else {
                format!("{}/", pkg.dir)
            };
            // rosidl reads only the files `rosidl_generate_interfaces` lists (L007 reports
            // the others); dual ROS 1/2 packages often keep a ROS 1 set beside them.
            let Some(call) = &pkg.rosidl else { continue };
            let rel = cx.ix.file(f).rel_path.strip_prefix(&prefix).unwrap_or("");
            if call.complete && !call.files.iter().any(|x| x == rel) {
                continue;
            }
            // A list built from globs: a `ros1/` set beside it belongs to the ROS 1 build.
            if !call.complete && rel.split('/').any(|c| c == "ros1") {
                continue;
            }
            let own: BTreeSet<&str> = cx
                .ix
                .interface_files
                .iter()
                .filter(|p| p.starts_with(&prefix) && p.ends_with(".msg"))
                .filter_map(|p| p.rsplit('/').next()?.strip_suffix(".msg"))
                .collect();
            check_file(cx, f, &own, out);
        }
    }
}

fn check_file(cx: &Context, fid: FileId, own: &BTreeSet<&str>, out: &mut Vec<Diagnostic>) {
    let file = cx.ix.file(fid);
    let rel = &file.rel_path;
    let text = &file.text;
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let at = |s: usize, e: usize| Loc::new(fid, s, e);
    if !type_re().is_match(stem) {
        out.push(Diagnostic::new(
            "I001",
            at(0, 0),
            format!("interface name `{stem}` is not CamelCase (`^[A-Z][A-Za-z0-9]*$`); rosidl rejects the file, so the package does not build"),
        ));
    }
    // Lines with their byte offsets.
    let mut lines = Vec::new();
    let mut pos = 0;
    for l in text.split('\n') {
        lines.push((pos, l));
        pos += l.len() + 1;
    }
    let seps: Vec<usize> = lines
        .iter()
        .filter(|(_, l)| l.trim_end_matches('\r') == "---")
        .map(|(s, _)| *s)
        .collect();
    let near: Vec<usize> = lines
        .iter()
        .filter(|(_, l)| {
            let t = l.trim();
            t.starts_with("---") && t != l.trim_end_matches('\r')
                || t.len() > 3 && t.chars().all(|c| c == '-')
        })
        .map(|(s, _)| *s)
        .collect();
    let want = match ext {
        "srv" => Some((
            1,
            "a service needs exactly one `---` line between request and response",
        )),
        "action" => Some((
            2,
            "an action needs exactly two `---` lines (goal, result, feedback)",
        )),
        _ => None,
    };
    if let Some((n, why)) = want {
        if seps.len() != n {
            let loc = near
                .first()
                .or(seps.get(n))
                .map_or(at(0, 0), |s| at(*s, *s + 3));
            let extra = if near.is_empty() {
                String::new()
            } else {
                " (a separator line must be exactly `---`, without spaces or extra dashes)".into()
            };
            out.push(Diagnostic::new(
                "I002",
                loc,
                format!("`{name}` has {} `---` line(s): {why}{extra}; rosidl stops the build with \"Could not find separator\"", seps.len()),
            ));
        }
    }
    // Fields and constants, per section.
    let mut names: BTreeSet<String> = BTreeSet::new();
    for (start, raw) in &lines {
        let line = raw.trim_end_matches('\r');
        if line == "---" {
            names.clear();
            continue;
        }
        let code = line.split('#').next().unwrap_or("").replace('\t', " ");
        let code = code.trim();
        if code.is_empty() {
            continue;
        }
        let lead = raw.len() - raw.trim_start().len();
        let s = start + lead;
        let (ty, rest) = code.split_once(' ').unwrap_or((code, ""));
        let rest = rest.trim_start();
        if rest.is_empty() {
            out.push(Diagnostic::new(
                "I002",
                at(s, s + code.len()),
                format!(
                    "`{code}` has a type but no name; rosidl stops with InvalidFieldDefinition"
                ),
            ));
            continue;
        }
        let name_off = s + code.find(rest).unwrap_or(0);
        let base = base_type(ty);
        let constant = rest.find('=').map(|i| rest[..i].trim());
        let (n, is_const) = match constant {
            Some(c) => (c.to_string(), true),
            None => (rest.split(' ').next().unwrap_or(rest).to_string(), false),
        };
        let nloc = at(name_off, name_off + n.len());
        if is_const {
            if !constant_re().is_match(&n) {
                let up = n.to_ascii_uppercase();
                let mut d = Diagnostic::new(
                    "I001",
                    nloc,
                    format!(
                        "constant name `{n}` must be upper case (`^[A-Z]([A-Z0-9_]?[A-Z0-9]+)*$`); rosidl rejects the file"
                    ),
                );
                if constant_re().is_match(&up) {
                    d = d.fix(rename(fid, nloc, &up));
                }
                out.push(d);
            }
            if !PRIMITIVE.contains(&ty) {
                out.push(Diagnostic::new(
                    "I002",
                    at(s, s + ty.len()),
                    format!("constant `{n}` has type `{ty}`; constants must have a primitive type (not an array or a message)"),
                ));
            }
        } else if !field_re().is_match(&n) {
            let fixed = snake(&n);
            let mut d = Diagnostic::new(
                "I001",
                nloc,
                format!(
                    "field name `{n}` must be lower case with single underscores (`{fixed}`); rosidl rejects the file, so the package does not build"
                ),
            );
            if field_re().is_match(&fixed) {
                d = d.fix(rename(fid, nloc, &fixed));
            }
            out.push(d);
        }
        if !names.insert(n.clone()) {
            out.push(Diagnostic::new(
                "I002",
                nloc,
                format!("`{n}` is defined twice in this section; rosidl rejects duplicate names"),
            ));
        }
        if !is_const && !base.contains('/') && !PRIMITIVE.contains(&base) && !own.contains(base) {
            let hint = match base {
                "Header" => " ROS 1 resolved a bare `Header`; ROS 2 needs `std_msgs/Header` (and a dependency on std_msgs).".to_string(),
                _ => format!(" Write it with its package (`<package>/{base}`)."),
            };
            out.push(Diagnostic::new(
                "I002",
                at(s, s + base.len()),
                format!("type `{base}` has no package and is not an interface of this package, so rosidl cannot resolve it.{hint}"),
            ));
        }
    }
}

/// Renaming a field also renames it in every program that uses it: never applied on its own.
fn rename(fid: FileId, loc: Loc, to: &str) -> Fix {
    Fix {
        description: format!("rename to `{to}` (and update the code that uses it)"),
        safety: FixSafety::Suggestion,
        edits: vec![TextEdit {
            file: fid,
            start: loc.start,
            end: loc.end,
            replacement: to.into(),
        }],
    }
}

#[cfg(test)]
mod tests {
    use crate::testutil::analyze_files;

    #[test]
    fn interface_checks() {
        let pkg = "<package format=\"3\"><name>m</name><buildtool_depend>rosidl_default_generators</buildtool_depend><member_of_group>rosidl_interface_packages</member_of_group></package>";
        let d = analyze_files(&[
            ("m/package.xml", pkg),
            (
                "m/CMakeLists.txt",
                "project(m)\nfind_package(rosidl_default_generators REQUIRED)\nrosidl_generate_interfaces(${PROJECT_NAME} \"msg/Good.msg\" \"msg/Good2.msg\" \"msg/bad_name.msg\" \"srv/Do.srv\" \"action/Go.action\")\nament_package()\n",
            ),
            // Not listed: never read by rosidl.
            ("m/msg/Old.msg", "Header header\n"),
            (
                "m/msg/Good.msg",
                "# comment\nstd_msgs/Header header\nint32 count 0\nint32[<=3] small\nstring<=10 tag\nGood2 other\nuint8 MODE_A=1\n",
            ),
            ("m/msg/Good2.msg", "float64 x\n"),
            (
                "m/msg/bad_name.msg",
                "int32 myField\nint32 a__b\nHeader header\nuint8 mode_b=2\nint32 x\nint32 x\nint32\nstd_msgs/Header C=1\n",
            ),
            ("m/srv/Do.srv", "int32 a\n--- \nint32 b\n"),
            (
                "m/action/Go.action",
                "int32 a\n---\nint32 b\n---\nint32 c\n",
            ),
        ]);
        let got: Vec<(&str, &str)> = d
            .iter()
            .filter(|x| x.rule.starts_with('I'))
            .map(|x| (x.rule, x.message.split('`').nth(1).unwrap_or("")))
            .collect();
        for want in [
            ("I001", "bad_name"),
            ("I001", "myField"),
            ("I001", "a__b"),
            ("I002", "Header"),
            ("I001", "mode_b"),
            ("I002", "x"),
            ("I002", "int32"),
            ("I002", "C"),
            ("I002", "Do.srv"),
        ] {
            assert!(got.contains(&want), "missing {want:?} in {got:?}");
        }
        assert_eq!(
            d.iter()
                .filter(|x| x.rule == "I002" && x.message.contains("`Header`"))
                .count(),
            1,
            "{got:?}"
        );
        assert!(
            !got.iter().any(|(_, f)| [
                "Good.msg",
                "Go.action",
                "count",
                "other",
                "small",
                "tag",
                "MODE_A"
            ]
            .contains(f)),
            "{got:?}"
        );
        let fix = d
            .iter()
            .find(|x| x.message.contains("`myField`"))
            .and_then(|x| x.fix.as_ref())
            .unwrap();
        assert_eq!(fix.edits[0].replacement, "my_field");
    }
}
