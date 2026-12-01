//! Navigation for the language server: hover, go-to-definition and find-references for
//! parameters and topics, from the resolved launch graph.
//!
//! A parameter is a (node, name) pair: its declaration in code and every launch or YAML
//! value given to it. A topic is its resolved name: every publisher, subscription and
//! remap that ends up on it, across all launched nodes.

use crate::engine::Analysis;
use crate::facts::{EndpointKind, NamePattern};
use crate::resolve::{declared_params, instance_endpoints, is_load_marker};
use crate::source::{FileId, Loc};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Symbol {
    /// (fully qualified node, parameter name)
    Param(String, String),
    /// Resolved topic name
    Topic(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Declaration,
    Value,
    Publisher,
    Subscriber,
    Remap,
}

/// Every place a symbol occurs: (symbol, role, location).
pub fn occurrences(a: &Analysis) -> Vec<(Symbol, Role, Loc)> {
    let mut out: BTreeSet<(Symbol, Role, (FileId, usize, usize))> = BTreeSet::new();
    let key = |l: Loc| (l.file, l.start, l.end);
    for (_, _, n) in a.graph.instances() {
        let Some(fq) = n.fq_name.clone() else {
            continue;
        };
        let decls = declared_params(&a.index, n);
        for d in &decls {
            if let NamePattern::Exact(x) = &d.name {
                out.insert((
                    Symbol::Param(fq.clone(), x.clone()),
                    Role::Declaration,
                    key(d.loc),
                ));
            }
        }
        for b in &n.params {
            if !is_load_marker(b) {
                out.insert((
                    Symbol::Param(fq.clone(), b.name.clone()),
                    Role::Value,
                    key(b.key_loc),
                ));
            }
        }
        let (eps, _) = instance_endpoints(&a.index, n);
        for e in eps {
            if !e.kind.is_topic() {
                continue;
            }
            let role = if e.kind == EndpointKind::Publisher {
                Role::Publisher
            } else {
                Role::Subscriber
            };
            let t = Symbol::Topic(e.name.clone());
            out.insert((t.clone(), role, key(e.loc)));
            if let Some(r) = e.remapped_by {
                out.insert((t, Role::Remap, key(r)));
            }
        }
    }
    out.into_iter()
        .map(|(s, r, (f, a, b))| (s, r, Loc::new(f, a, b)))
        .collect()
}

/// Byte offset of an LSP position (0-based line, character counted in chars, as rosfix
/// reports ranges).
pub fn offset(text: &str, line: usize, character: usize) -> Option<usize> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let rest = &text[start..];
    let end = rest.find('\n').unwrap_or(rest.len());
    let col = rest[..end]
        .char_indices()
        .nth(character)
        .map_or(end, |(i, _)| i);
    Some(start + col)
}

/// The symbols at a byte offset of a file, innermost span first.
pub fn at(occ: &[(Symbol, Role, Loc)], file: FileId, byte: usize) -> Vec<Symbol> {
    let mut hits: Vec<&(Symbol, Role, Loc)> = occ
        .iter()
        .filter(|(_, _, l)| l.file == file && l.start <= byte && byte <= l.end.max(l.start + 1))
        .collect();
    hits.sort_by_key(|(_, _, l)| l.end - l.start);
    let mut out: Vec<Symbol> = Vec::new();
    for (s, _, _) in hits {
        if !out.contains(s) {
            out.push(s.clone());
        }
    }
    out
}

fn place(a: &Analysis, l: Loc) -> String {
    let f = a.index.file(l.file);
    format!("{}:{}", f.rel_path, f.line_col(l.start).0)
}

/// Hover text (Markdown) for a symbol.
pub fn hover(a: &Analysis, occ: &[(Symbol, Role, Loc)], s: &Symbol) -> String {
    match s {
        Symbol::Param(node, name) => {
            let reports = crate::why::why(a, node, Some(name));
            format!("```text\n{}```", crate::why::text(&reports, node))
        }
        Symbol::Topic(t) => {
            let mut text = format!("**topic `{t}`**\n");
            for (role, title) in [
                (Role::Publisher, "Publishers"),
                (Role::Subscriber, "Subscribers"),
            ] {
                let at: Vec<String> = occ
                    .iter()
                    .filter(|(x, r, _)| x == s && *r == role)
                    .map(|(_, _, l)| place(a, *l))
                    .collect();
                if at.is_empty() {
                    text.push_str(&format!("\n{title}: none in the launch graph\n"));
                } else {
                    text.push_str(&format!("\n{title}:\n"));
                    for p in at {
                        text.push_str(&format!("- {p}\n"));
                    }
                }
            }
            text
        }
    }
}

/// Where a symbol is defined: a parameter's declaration, a topic's publishers.
pub fn definition(occ: &[(Symbol, Role, Loc)], s: &Symbol) -> Vec<Loc> {
    let want = match s {
        Symbol::Param(..) => Role::Declaration,
        Symbol::Topic(_) => Role::Publisher,
    };
    occ.iter()
        .filter(|(x, r, _)| x == s && *r == want)
        .map(|(_, _, l)| *l)
        .collect()
}

/// Every occurrence of a symbol.
pub fn references(occ: &[(Symbol, Role, Loc)], s: &Symbol, include_declaration: bool) -> Vec<Loc> {
    occ.iter()
        .filter(|(x, r, _)| x == s && (include_declaration || *r != Role::Declaration))
        .map(|(_, _, l)| *l)
        .collect()
}

/// Inline values for launch arguments: after each `LaunchConfiguration('x')` (Python) and
/// `$(var x)` (XML, YAML), the value `x` has there, as (byte offset, label). An argument
/// with different values in different launch graphs (the file is included with other
/// arguments) shows each of them; one with no known value shows nothing.
pub fn launch_arg_hints(a: &Analysis, file: FileId) -> Vec<(usize, String)> {
    let mut values: std::collections::BTreeMap<&str, BTreeSet<&str>> = Default::default();
    for r in &a.graph.roots {
        for (f, args) in &r.arg_values {
            if *f == file {
                for (k, v) in args {
                    if let Some(v) = v {
                        values.entry(k.as_str()).or_default().insert(v.as_str());
                    }
                }
            }
        }
    }
    if values.is_empty() {
        return Vec::new();
    }
    let text = &a.index.file(file).text;
    let mut out = Vec::new();
    let mut push = |end: usize, name: &str| {
        if let Some(vs) = values.get(name) {
            let shown: Vec<String> = vs
                .iter()
                .map(|v| {
                    let v = crate::why::display_value(v);
                    if v.chars().count() > 40 {
                        format!("{}…", v.chars().take(39).collect::<String>())
                    } else {
                        v
                    }
                })
                .collect();
            out.push((end, format!("= {}", shown.join(" | "))));
        }
    };
    for (i, _) in text.match_indices("LaunchConfiguration(") {
        let rest = &text[i + "LaunchConfiguration(".len()..];
        let r = rest.trim_start();
        let Some(q) = r.chars().next().filter(|c| *c == '\'' || *c == '"') else {
            continue;
        };
        let Some(len) = r[1..].find(q) else { continue };
        let name = &r[1..1 + len];
        let Some(close) = rest.find(')') else {
            continue;
        };
        push(i + "LaunchConfiguration(".len() + close + 1, name);
    }
    for (i, _) in text.match_indices("$(var ") {
        let rest = &text[i + 6..];
        let Some(close) = rest.find(')') else {
            continue;
        };
        push(i + 6 + close + 1, rest[..close].trim());
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::offset;

    #[test]
    fn offsets() {
        let t = "ab\ncdé\nx";
        assert_eq!(offset(t, 0, 0), Some(0));
        assert_eq!(offset(t, 1, 2), Some(5));
        assert_eq!(offset(t, 1, 9), Some(7)); // past the end of the line: its end
        assert_eq!(offset(t, 2, 0), Some(t.len() - 1));
        assert_eq!(offset(t, 5, 0), None);
    }
}
