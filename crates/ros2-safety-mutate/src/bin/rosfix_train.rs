//! rosfix-train: trains the built-in fix ranker (`rosfix::assist::learned`) in plain Rust.
//!
//! Data:
//! - **synthetic** (always): the real parameter names declared by upstream nodes, taken from
//!   the embedded knowledge packs (Nav2, ros2_controllers, slam_toolbox, …), corrupted the way
//!   people get them wrong (typos, abbreviations, dropped/swapped words, camelCase, plurals).
//!   The options are the other parameters of the same node, exactly as rosfix offers them.
//!   Some cases deliberately leave the right answer out, so the ranker learns to answer
//!   "none of these" instead of picking the least bad option.
//! - **JSONL** (optional, `--data f.jsonl`): `{"current", "options", "answer", "repo"}` lines,
//!   e.g. from `rosfix-bench --emit-dataset` or `training/mine_fixes.py`. With `"answer": null`
//!   (the right name is not among the options) the line must name it in `"target"`;
//!   `rosfix-bench --tier-cases` writes such lines, with `"rule"` and `"context"`.
//!   `--no-synthetic` trains and evaluates on these lines alone.
//!
//! Evaluation is on held-out packages/repositories **and names**: a held-out case whose name
//! also occurs in training is dropped (packages share names, e.g. Nav2 base-class parameters).
//! It is compared against the lexical ranker with the same abstention rule rosfix uses at
//! runtime, and repeated over 5 package folds (mean ± sd). Fold 0 is the shipped model. The
//! weights are written only if, summed over all folds, the learned ranker is correct more often
//! than the lexical one and makes no more wrong edits (`--force` overrides).
//!
//! `--dump-tier cases.jsonl` writes the same cases with their rule, source context and the
//! exact input texts for the downloadable tiers, and exits without training.
//!
//! Calibration lowers every score until the learned ranker makes no more wrong edits than the
//! lexical one on a calibration fold. `--calib-ratio R` asks for at most R times as many
//! (R < 1 leaves a safety margin for unseen packages) and `--max-shift S` raises the limit of
//! that lowering (default 4.0). A comma list (`--calib-ratio 0.4,0.6,0.8`) evaluates every
//! ratio on the same trained models and ships the one that passes the gate with the most
//! correct picks. `--per-rule-calib` gives each rule its own shift (`--sweep-per-rule`
//! evaluates both). `--seeds N` trains an ensemble of N models and averages their scores;
//! `--absent-weight W` weighs answer-absent cases W times in training. `--compare old.rs`
//! scores an earlier single-model `learned_weights.rs` on the same fold-0 held-out cases.
//!
//! Usage: rosfix-train [--data f.jsonl]... [--no-synthetic] [--calib-ratio R[,R...]] [--max-shift S] [--per-rule-calib | --sweep-per-rule] [--seeds N] [--absent-weight W] [--compare old.rs] [--epochs N] [--seed N] [--out learned_weights.rs] [--force] [--dump-tier cases.jsonl] [--decisions held_out.jsonl] [--base-scores scores.jsonl]

use rosfix::assist::learned::{N_FEATURES, N_HIDDEN, Weights, features, mean_score};
use rosfix::assist::{TOP_K, decide, decide_lexical, lexical};
use rosfix::facts::ParamType;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

// ---------------------------------------------------------------------------- rng

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    fn normal(&mut self) -> f32 {
        let (u, v) = (self.unit().max(1e-7), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }
}

// ---------------------------------------------------------------------------- corruptions

const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz_";

fn typo(s: &str, rng: &mut Rng) -> String {
    let mut c: Vec<char> = s.chars().collect();
    if c.len() < 3 {
        return s.to_string();
    }
    let i = 1 + rng.below(c.len() - 1);
    match rng.below(4) {
        0 => {
            c.remove(i);
        }
        1 => c.insert(i, LETTERS[rng.below(LETTERS.len() - 1)] as char),
        2 => c[i] = LETTERS[rng.below(LETTERS.len() - 1)] as char,
        _ => {
            if i + 1 < c.len() {
                c.swap(i, i + 1);
            } else {
                c.swap(i - 1, i);
            }
        }
    }
    c.into_iter().collect()
}

fn words(s: &str) -> Vec<String> {
    s.split('_').map(str::to_string).collect()
}

fn abbreviate(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    let idx: Vec<usize> = (0..w.len()).filter(|i| w[*i].len() >= 4).collect();
    if idx.is_empty() {
        return s.to_string();
    }
    for _ in 0..1 + rng.below(2) {
        let i = idx[rng.below(idx.len())];
        let full = w[i].clone();
        let known: Vec<&str> = lexical::ABBREV
            .iter()
            .filter(|(a, f)| *f == full && a.len() < full.len())
            .map(|(a, _)| *a)
            .collect();
        w[i] = if !known.is_empty() && rng.below(3) > 0 {
            known[rng.below(known.len())].to_string()
        } else {
            full.chars().take(3 + rng.below(2)).collect()
        };
    }
    w.join("_")
}

fn drop_word(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    if w.len() < 3 {
        return s.to_string();
    }
    w.remove(rng.below(w.len()));
    w.join("_")
}

fn swap_words(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    if w.len() < 2 {
        return s.to_string();
    }
    let i = rng.below(w.len() - 1);
    w.swap(i, i + 1);
    w.join("_")
}

fn camel(s: &str, _rng: &mut Rng) -> String {
    let mut out = String::new();
    for (i, w) in words(s).iter().enumerate() {
        let mut ch = w.chars();
        match (i, ch.next()) {
            (0, Some(f)) => {
                out.push(f);
                out.extend(ch);
            }
            (_, Some(f)) => {
                out.extend(f.to_uppercase());
                out.extend(ch);
            }
            _ => {}
        }
    }
    out
}

fn plural(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    let i = rng.below(w.len());
    if w[i].ends_with('s') && w[i].len() > 3 {
        w[i].pop();
    } else {
        w[i].push('s');
    }
    w.join("_")
}

fn abbrev_typo(s: &str, rng: &mut Rng) -> String {
    let a = abbreviate(s, rng);
    typo(&a, rng)
}

fn double_typo(s: &str, rng: &mut Rng) -> String {
    let a = typo(s, rng);
    typo(&a, rng)
}

type Op = (&'static str, fn(&str, &mut Rng) -> String);
const OPS: &[Op] = &[
    ("typo", typo),
    ("double_typo", double_typo),
    ("abbreviation", abbreviate),
    ("abbrev+typo", abbrev_typo),
    ("dropped_word", drop_word),
    ("swapped_words", swap_words),
    ("camelCase", camel),
    ("plural", plural),
];

// ---------------------------------------------------------------------------- data

struct Case {
    op: String,
    /// Fold 0..FOLDS by package / repository. A run uses one fold as held-out test, the
    /// next one for calibration and the rest for training (fold 0 = the shipped model).
    fold: u8,
    /// The real name the case was made from (the intended answer, or the name whose
    /// corruption is offered without it). Evaluation drops held-out cases whose name also
    /// occurs in training: packages share names (e.g. every Nav2 server declares
    /// `action_server_result_timeout`), so package-disjoint alone is not name-disjoint.
    target: String,
    current: String,
    options: Vec<String>,
    /// Index of the right option, or None when the right answer is not among the options
    /// (then every pick is a wrong edit and the ranker must answer "none of these").
    answer: Option<usize>,
    x: Vec<[f32; N_FEATURES]>,
    /// Rule of the finding (`P003` unknown parameter, `L001` unknown executable) and the
    /// source lines around the repair site, as `assist::context_lines` gives them at runtime.
    /// Only the downloadable tiers read these (`--dump-tier`); the built-in ranker does not.
    rule: String,
    context: String,
}

fn make_case(
    op: &str,
    fold: u8,
    target: &str,
    current: String,
    pool: &[String],
    answer: Option<&str>,
) -> Option<Case> {
    if pool.is_empty() || pool.contains(&current) {
        return None; // the "wrong" text is itself a valid name: not an error
    }
    let options: Vec<String> = lexical::rank(&current, pool)
        .into_iter()
        .take(TOP_K)
        .map(|x| x.0)
        .collect();
    let answer = match answer {
        Some(a) => Some(options.iter().position(|c| c == a)?),
        None => None,
    };
    let x = features(&current, &options);
    Some(Case {
        op: op.to_string(),
        fold,
        target: target.to_string(),
        current,
        options,
        answer,
        x,
        rule: "P003".to_string(),
        context: String::new(),
    })
}

/// What a group of names is: one node's parameters or one package's executables.
enum GroupKind {
    Params {
        node: String,
        types: BTreeMap<String, ParamType>,
    },
    Executables {
        package: String,
    },
}

fn yaml_value(t: Option<ParamType>) -> &'static str {
    match t {
        Some(ParamType::Bool) => "true",
        Some(ParamType::Int) => "10",
        Some(ParamType::Double) => "0.5",
        Some(ParamType::Str) => "\"\"",
        Some(
            ParamType::BoolArray
            | ParamType::IntArray
            | ParamType::DoubleArray
            | ParamType::StrArray
            | ParamType::ByteArray,
        ) => "[]",
        _ => "0",
    }
}

/// Gives a synthetic case the rule and the source lines a real finding of its kind has: a
/// parameter file block (with up to three other parameters of the node, never ones offered
/// as options, since rosfix does not offer parameters that are already set) or a launch
/// `Node(...)` call. Uses its own RNG seeded from the case, so the cases themselves, and the
/// built-in ranker trained on them, do not change.
fn add_context(c: &mut Case, kind: &GroupKind, pool: &[String]) {
    let seed = rosfix::util::fnv1a(format!("{}|{}|{}", c.op, c.target, c.current).as_bytes());
    let mut rng = Rng(seed | 1);
    match kind {
        GroupKind::Params { node, types } => {
            let free: Vec<&String> = pool
                .iter()
                .filter(|p| **p != c.target && !c.options.contains(p))
                .collect();
            let mut sib: Vec<&String> = Vec::new();
            for _ in 0..rng.below(4) {
                if free.is_empty() {
                    break;
                }
                let s = free[rng.below(free.len())];
                if !sib.contains(&s) {
                    sib.push(s);
                }
            }
            let before = rng.below(sib.len() + 1);
            let line = |n: &str, t: Option<ParamType>| format!("    {n}: {}", yaml_value(t));
            let mut lines = vec![format!("{node}:"), "  ros__parameters:".to_string()];
            for s in &sib[..before] {
                lines.push(line(s, types.get(*s).copied()));
            }
            lines.push(line(&c.current, types.get(&c.target).copied()));
            for s in &sib[before..] {
                lines.push(line(s, types.get(*s).copied()));
            }
            // context_lines: the site's line and CONTEXT_LINES on each side.
            let at = 2 + before;
            let lo = at.saturating_sub(rosfix::assist::CONTEXT_LINES);
            let hi = (at + rosfix::assist::CONTEXT_LINES + 1).min(lines.len());
            c.rule = "P003".to_string();
            c.context = lines[lo..hi].join("\n");
        }
        GroupKind::Executables { package } => {
            c.rule = "L001".to_string();
            c.context = format!(
                "    Node(\n        package='{package}',\n        executable='{}',\n        output='screen',\n    ),",
                c.current
            );
        }
    }
}

const FOLDS: u8 = 5;

fn fold_of(group: &str) -> u8 {
    (rosfix::util::fnv1a(group.as_bytes()) % FOLDS as u64) as u8
}

fn synthetic(rng: &mut Rng, per_name: usize) -> Vec<Case> {
    // (package, node) → parameter names; executables per package as a second kind of set.
    let mut groups: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut kinds: BTreeMap<String, GroupKind> = BTreeMap::new();
    for distro in ["humble", "jazzy", "kilted"] {
        let Some(p) = rosfix::pack::embedded(distro) else {
            continue;
        };
        for (pkg, pp) in &p.packages {
            for (name, node) in pp.executables.iter().chain(pp.components.iter()) {
                let key = format!("{pkg}|{name}");
                let set = groups.entry(key.clone()).or_default();
                set.extend(
                    node.params
                        .iter()
                        .map(|x| x.name.literal().to_string())
                        .filter(|n| n.len() >= 3 && !n.contains('*')),
                );
                let kind = kinds.entry(key).or_insert_with(|| GroupKind::Params {
                    node: node.default_name.clone().unwrap_or_else(|| name.clone()),
                    types: BTreeMap::new(),
                });
                if let GroupKind::Params { types, .. } = kind {
                    for x in &node.params {
                        types.entry(x.name.literal().to_string()).or_insert(x.ty);
                    }
                }
            }
            let key = format!("{pkg}|<executables>");
            let exes = groups.entry(key.clone()).or_default();
            exes.extend(pp.executables.keys().cloned());
            kinds.entry(key).or_insert_with(|| GroupKind::Executables {
                package: pkg.clone(),
            });
        }
    }
    let all_names: Vec<String> = groups
        .values()
        .flatten()
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut cases = Vec::new();
    for (key, names) in &groups {
        if names.len() < 3 {
            continue;
        }
        let fold = fold_of(key.split('|').next().unwrap_or(""));
        let pool: Vec<String> = names.iter().cloned().collect();
        let kind = &kinds[key];
        let mut push = |c: Option<Case>| {
            if let Some(mut c) = c {
                add_context(&mut c, kind, &pool);
                cases.push(c);
            }
        };
        for target in &pool {
            for _ in 0..per_name {
                let (op, f) = OPS[rng.below(OPS.len())];
                let cur = f(target, rng);
                if cur == *target {
                    continue;
                }
                push(make_case(
                    op,
                    fold,
                    target,
                    cur.clone(),
                    &pool,
                    Some(target),
                ));
                // Same mistake, but the intended name is not offered (e.g. it belongs to
                // another node or another distribution): the ranker must abstain.
                if rng.below(2) == 0 {
                    let others: Vec<String> =
                        pool.iter().filter(|p| *p != target).cloned().collect();
                    push(make_case(
                        "absent: siblings only",
                        fold,
                        target,
                        cur,
                        &others,
                        None,
                    ));
                }
            }
            // A name from somewhere else entirely (like a remap of a topic the node never uses).
            if rng.below(2) == 0 {
                let stranger = all_names[rng.below(all_names.len())].clone();
                push(make_case(
                    "absent: unrelated name",
                    fold,
                    &stranger,
                    stranger.clone(),
                    &pool,
                    None,
                ));
            }
        }
    }
    cases
}

fn jsonl(path: &PathBuf) -> Vec<Case> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let (Some(cur), Some(opts)) = (v["current"].as_str(), v["options"].as_array()) else {
            continue;
        };
        let options: Vec<String> = opts
            .iter()
            .filter_map(|o| o.as_str().map(str::to_string))
            .collect();
        // The right name: the answer's option, or `target` when it is not offered.
        let answer = match v["answer"].as_u64() {
            Some(a) => match options.get(a as usize) {
                Some(o) => Some(o.clone()),
                None => continue,
            },
            None if v["answer"].is_null() => None,
            None => continue,
        };
        let Some(target) = answer.clone().or(v["target"].as_str().map(str::to_string)) else {
            continue;
        };
        let repo = v["repo"].as_str().unwrap_or("?");
        let op = v["op"].as_str().unwrap_or("jsonl");
        if let Some(mut c) = make_case(
            &format!("data:{op}"),
            fold_of(repo),
            &target,
            cur.to_string(),
            &options,
            answer.as_deref(),
        ) {
            c.rule = v["rule"].as_str().unwrap_or("P003").to_string();
            c.context = v["context"].as_str().unwrap_or("").to_string();
            out.push(c);
        }
    }
    out
}

// ---------------------------------------------------------------------------- training

/// Index of a parameter in the flat (w1, b1, w2, b2) vector.
const P_B1: usize = N_HIDDEN * N_FEATURES;
const P_W2: usize = P_B1 + N_HIDDEN;
const P_B2: usize = P_W2 + N_HIDDEN;
const NP: usize = P_B2 + 1;

fn param(w: &mut Weights, k: usize) -> &mut f32 {
    match k {
        k if k < P_B1 => &mut w.w1[k / N_FEATURES][k % N_FEATURES],
        k if k < P_W2 => &mut w.b1[k - P_B1],
        k if k < P_B2 => &mut w.w2[k - P_W2],
        _ => &mut w.b2,
    }
}

/// Listwise training: softmax over the options plus the fixed "none of these" score.
/// Cases whose answer is absent weigh `absent_weight` times as much: a wrong pick there is
/// the costly mistake.
fn train(cases: &[&Case], epochs: usize, absent_weight: f32, rng: &mut Rng) -> Weights {
    let all: Vec<&[f32; N_FEATURES]> = cases.iter().flat_map(|c| c.x.iter()).collect();
    let n = all.len().max(1) as f32;
    let mut mean = [0.0f32; N_FEATURES];
    let mut std = [0.0f32; N_FEATURES];
    for x in &all {
        for i in 0..N_FEATURES {
            mean[i] += x[i] / n;
        }
    }
    for x in &all {
        for i in 0..N_FEATURES {
            std[i] += (x[i] - mean[i]).powi(2) / n;
        }
    }
    for s in &mut std {
        *s = s.sqrt().max(1e-3);
    }
    let mut w = Weights {
        mean,
        std,
        w1: [[0.0; N_FEATURES]; N_HIDDEN],
        b1: [0.0; N_HIDDEN],
        w2: [0.0; N_HIDDEN],
        b2: 0.0,
    };
    let scale = 1.0 / (N_FEATURES as f32).sqrt();
    for row in &mut w.w1 {
        for v in row.iter_mut() {
            *v = rng.normal() * scale;
        }
    }
    for v in &mut w.w2 {
        *v = rng.normal() * 0.25;
    }

    let (mut m, mut v) = (vec![0.0f32; NP], vec![0.0f32; NP]);
    let (lr, beta1, beta2, eps, decay) = (0.01f32, 0.9f32, 0.999f32, 1e-8f32, 1e-4f32);
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut t = 0i32;
    for epoch in 0..epochs {
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        let mut loss = 0.0f32;
        for chunk in order.chunks(32) {
            let mut g = vec![0.0f32; NP];
            for &ci in chunk {
                let c = cases[ci];
                let fw: Vec<_> = c.x.iter().map(|x| w.forward(x)).collect();
                let mut s: Vec<f32> = fw.iter().map(|f| f.2).collect();
                s.push(rosfix::assist::NONE_SCORE);
                let p = rosfix::assist::softmax(&s);
                let target = c.answer.unwrap_or(c.options.len());
                let cw = if c.answer.is_none() {
                    absent_weight
                } else {
                    1.0
                };
                loss -= cw * p[target].max(1e-9).ln();
                for (k, (z, h, _)) in fw.iter().enumerate() {
                    let gs = cw * (p[k] - f32::from(k == target));
                    g[P_B2] += gs;
                    for j in 0..N_HIDDEN {
                        g[P_W2 + j] += gs * h[j];
                        let dh = gs * w.w2[j] * (1.0 - h[j] * h[j]);
                        g[P_B1 + j] += dh;
                        for f in 0..N_FEATURES {
                            g[j * N_FEATURES + f] += dh * z[f];
                        }
                    }
                }
            }
            t += 1;
            let bs = chunk.len() as f32;
            for (k, gk) in g.iter().enumerate() {
                let p = param(&mut w, k);
                let gk = gk / bs + if k == P_B2 { 0.0 } else { decay * *p };
                m[k] = beta1 * m[k] + (1.0 - beta1) * gk;
                v[k] = beta2 * v[k] + (1.0 - beta2) * gk * gk;
                let mh = m[k] / (1.0 - beta1.powi(t));
                let vh = v[k] / (1.0 - beta2.powi(t));
                *p -= lr * mh / (vh.sqrt() + eps);
            }
        }
        if epoch % 5 == 0 || epoch + 1 == epochs {
            eprintln!(
                "epoch {epoch:>3}  loss {:.4}",
                loss / cases.len().max(1) as f32
            );
        }
    }
    w
}

// ---------------------------------------------------------------------------- evaluation

/// [correct, abstained, wrong] per ranker. For cases without a right answer, "abstained"
/// is the correct outcome and every pick counts as wrong.
#[derive(Default, Clone, Copy)]
struct Tally {
    n: usize,
    lex: [usize; 3],
    learned: [usize; 3],
}

impl Tally {
    /// Wrong edits per case (both kinds of case together): the number that must not grow.
    fn wrong(a: [usize; 3]) -> usize {
        a[2]
    }

    fn add(&mut self, o: &Tally) {
        self.n += o.n;
        for i in 0..3 {
            self.lex[i] += o.lex[i];
            self.learned[i] += o.learned[i];
        }
    }
}

fn judge(pick: Option<usize>, answer: Option<usize>) -> usize {
    match (pick, answer) {
        (Some(p), Some(a)) if p == a => 0,
        (None, _) => 1,
        _ => 2,
    }
}

/// A set of cases with the uncalibrated ensemble scores and the lexical outcome computed
/// once, so calibration and every variant only subtract shifts.
struct Scored<'a> {
    cases: Vec<&'a Case>,
    raw: Vec<Vec<f32>>,
    lex: Vec<usize>,
}

impl<'a> Scored<'a> {
    fn new(cases: Vec<&'a Case>, members: &[Weights]) -> Self {
        let raw = cases
            .iter()
            .map(|c| c.x.iter().map(|x| mean_score(members, x)).collect())
            .collect();
        let lex = cases
            .iter()
            .map(|c| judge(decide_lexical(&c.current, &c.options), c.answer))
            .collect();
        Scored { cases, raw, lex }
    }

    fn learned(&self, i: usize, shift: f32) -> usize {
        let s: Vec<f32> = self.raw[i].iter().map(|v| v - shift).collect();
        judge(decide(&s).map(|x| x.0), self.cases[i].answer)
    }

    /// (learned wrong, lexical wrong) over the cases `keep` selects, at one shift.
    fn wrongs(&self, shift: f32, keep: &dyn Fn(&Case) -> bool) -> (usize, usize) {
        let (mut l, mut x) = (0, 0);
        for i in 0..self.cases.len() {
            if keep(self.cases[i]) {
                l += usize::from(self.learned(i, shift) == 2);
                x += usize::from(self.lex[i] == 2);
            }
        }
        (l, x)
    }

    fn evaluate(&self, cal: &Shifts) -> BTreeMap<String, Tally> {
        let mut t: BTreeMap<String, Tally> = BTreeMap::new();
        for (i, c) in self.cases.iter().enumerate() {
            let l = self.learned(i, cal.of(&c.rule));
            let group = if c.answer.is_some() {
                "ALL (answer offered)"
            } else {
                "ALL (answer absent)"
            };
            for key in [c.op.clone(), group.to_string(), "ALL".to_string()] {
                let e = t.entry(key).or_default();
                e.n += 1;
                e.learned[l] += 1;
                e.lex[self.lex[i]] += 1;
            }
        }
        t
    }
}

/// Calibration shifts: one per rule (rules with enough calibration cases) and a default.
#[derive(Clone, Default)]
struct Shifts {
    default: f32,
    rules: BTreeMap<String, f32>,
}

impl Shifts {
    fn of(&self, rule: &str) -> f32 {
        self.rules.get(rule).copied().unwrap_or(self.default)
    }
}

/// How calibration lowers the scores: until the learned ranker makes at most `ratio` times
/// the lexical ranker's wrong edits on the calibration fold, in steps of 0.1 up to
/// `max_shift`. With `per_rule`, each rule with at least [`MIN_RULE_CALIB`] calibration
/// cases gets its own shift by the same criterion; other rules use the global one.
#[derive(Clone, Copy)]
struct Calib {
    ratio: f32,
    max_shift: f32,
    per_rule: bool,
}

const MIN_RULE_CALIB: usize = 200;

fn smallest_shift(set: &Scored, o: Calib, keep: &dyn Fn(&Case) -> bool) -> f32 {
    let steps = (o.max_shift * 10.0).round() as u32;
    let mut shift = 0.0;
    for k in 0..=steps {
        shift = k as f32 * 0.1;
        let (l, x) = set.wrongs(shift, keep);
        if l as f32 <= o.ratio * x as f32 {
            break;
        }
    }
    shift
}

fn calibrate(set: &Scored, o: Calib) -> Shifts {
    let mut cal = Shifts {
        default: smallest_shift(set, o, &|_| true),
        rules: BTreeMap::new(),
    };
    if o.per_rule {
        let rules: BTreeSet<&str> = set.cases.iter().map(|c| c.rule.as_str()).collect();
        for r in rules {
            if set.cases.iter().filter(|c| c.rule == r).count() >= MIN_RULE_CALIB {
                cal.rules
                    .insert(r.to_string(), smallest_shift(set, o, &|c| c.rule == r));
            }
        }
    }
    cal
}

/// One calibration setting's outcome on one fold.
struct Variant {
    shifts: Shifts,
    /// Name-disjoint held-out result (what the gate and the report use).
    result: BTreeMap<String, Tally>,
    /// Package-disjoint only (the old measure), for comparison.
    leaky: BTreeMap<String, Tally>,
}

struct FoldRun {
    members: Vec<Weights>,
    n_train: usize,
    n_calib: usize,
    n_test: usize,
    /// Held-out cases dropped because their name also occurs in training.
    n_test_leaked: usize,
    /// One per calibration setting, in the order given.
    variants: Vec<Variant>,
}

#[derive(Clone, Copy)]
struct TrainOpts {
    epochs: usize,
    seeds: usize,
    absent_weight: f32,
}

/// Trains on all folds except `test` and `test + 1`, calibrates on `test + 1`, evaluates on
/// `test`. Calibration and test keep only cases whose name never occurs in training.
/// `opts.seeds` members are trained with different initialisations and shuffles; member 0
/// uses `rng` exactly as a single model did before ensembles.
fn run_fold(cases: &[Case], test: u8, opts: TrainOpts, calibs: &[Calib], rng: &mut Rng) -> FoldRun {
    let calib = (test + 1) % FOLDS;
    let train_set: Vec<&Case> = cases
        .iter()
        .filter(|c| c.fold != test && c.fold != calib)
        .collect();
    let seen: BTreeSet<&str> = train_set.iter().map(|c| c.target.as_str()).collect();
    let unseen = |fold: u8| -> Vec<&Case> {
        cases
            .iter()
            .filter(|c| c.fold == fold && !seen.contains(c.target.as_str()))
            .collect()
    };
    let base = rng.0;
    let members: Vec<Weights> = (0..opts.seeds.max(1))
        .map(|m| {
            if m == 0 {
                train(&train_set, opts.epochs, opts.absent_weight, rng)
            } else {
                let mut r = Rng(base ^ (0x5851_f42d_4c95_7f2d_u64.wrapping_mul(m as u64)));
                train(&train_set, opts.epochs, opts.absent_weight, &mut r)
            }
        })
        .collect();
    let calib_set = Scored::new(unseen(calib), &members);
    let test_all = Scored::new(cases.iter().filter(|c| c.fold == test).collect(), &members);
    let test_set = Scored::new(unseen(test), &members);
    let variants = calibs
        .iter()
        .map(|&o| {
            let shifts = calibrate(&calib_set, o);
            Variant {
                result: test_set.evaluate(&shifts),
                leaky: test_all.evaluate(&shifts),
                shifts,
            }
        })
        .collect();
    FoldRun {
        n_train: train_set.len(),
        n_calib: calib_set.cases.len(),
        n_test: test_set.cases.len(),
        n_test_leaked: test_all.cases.len() - test_set.cases.len(),
        members,
        variants,
    }
}

fn render(members: &[Weights], shifts: &Shifts, note: &str) -> String {
    let arr = |v: &[f32]| {
        v.iter()
            .map(|x| format!("{x:.6}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// Generated by `rosfix-train` — do not edit by hand.\n// {note}"
    );
    let _ = writeln!(
        s,
        "#[allow(clippy::excessive_precision)]\nstatic BUILTIN: Model = Model {{\n    members: &["
    );
    for w in members {
        let _ = writeln!(s, "        Weights {{");
        let _ = writeln!(s, "            mean: [{}],", arr(&w.mean));
        let _ = writeln!(s, "            std: [{}],", arr(&w.std));
        let _ = writeln!(s, "            w1: [");
        for row in &w.w1 {
            let _ = writeln!(s, "                [{}],", arr(row));
        }
        let _ = writeln!(s, "            ],");
        let _ = writeln!(s, "            b1: [{}],", arr(&w.b1));
        let _ = writeln!(s, "            w2: [{}],", arr(&w.w2));
        let _ = writeln!(s, "            b2: {:.6},", w.b2);
        let _ = writeln!(s, "        }},");
    }
    let _ = writeln!(s, "    ],");
    let rules: Vec<String> = shifts
        .rules
        .iter()
        .map(|(r, v)| format!("({r:?}, {v:.1})"))
        .collect();
    let _ = writeln!(s, "    shifts: &[{}],", rules.join(", "));
    let _ = writeln!(s, "    default_shift: {:.1},", shifts.default);
    let _ = writeln!(s, "}};");
    s
}

/// Reads a single-model `learned_weights.rs` as written before ensembles (`static BUILTIN:
/// Weights = …`), to compare an earlier model on the same held-out cases.
fn parse_old_weights(path: &PathBuf) -> Option<Weights> {
    let text = std::fs::read_to_string(path).ok()?;
    let body = &text[text.find("static BUILTIN")?..];
    let nums: Vec<f32> = body
        .split(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == 'e'))
        .filter(|t| t.contains('.'))
        .filter_map(|t| t.parse().ok())
        .collect();
    if nums.len() != 2 * N_FEATURES + NP {
        return None;
    }
    let mut w = Weights {
        mean: [0.0; N_FEATURES],
        std: [0.0; N_FEATURES],
        w1: [[0.0; N_FEATURES]; N_HIDDEN],
        b1: [0.0; N_HIDDEN],
        w2: [0.0; N_HIDDEN],
        b2: 0.0,
    };
    w.mean.copy_from_slice(&nums[..N_FEATURES]);
    w.std.copy_from_slice(&nums[N_FEATURES..2 * N_FEATURES]);
    for (k, v) in nums[2 * N_FEATURES..].iter().enumerate() {
        *param(&mut w, k) = *v;
    }
    Some(w)
}

/// Writes every case as one JSON line for the downloadable-tier trainer: the same cases,
/// folds and name-disjoint targets the built-in ranker uses, plus `inputs`, the exact text
/// the tier scores for each option (`assist::registry::input_text`, shared with runtime).
fn dump_tier_cases(cases: &[Case], path: &PathBuf) -> usize {
    let mut s = String::new();
    for c in cases {
        let q = rosfix::assist::Query {
            rule: &c.rule,
            current: &c.current,
            candidates: &c.options,
            context: &c.context,
            // Generated and mined cases carry no site facts.
            distro: "",
            package: "",
            deps: "",
            severity: "",
            message: "",
        };
        let inputs: Vec<String> = c
            .options
            .iter()
            .map(|o| rosfix::assist::registry::input_text(&q, o))
            .collect();
        let line = serde_json::json!({
            "fold": c.fold,
            "op": c.op,
            "target": c.target,
            "rule": c.rule,
            "current": c.current,
            "options": c.options,
            "answer": c.answer,
            "inputs": inputs,
        });
        s.push_str(&line.to_string());
        s.push('\n');
    }
    std::fs::write(path, s).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    cases.len()
}

/// One JSON line per name-disjoint held-out case of every fold: the case's index in the
/// `--dump-tier` file (same arguments give the same cases in the same order), and the
/// built-in (calibrated fold model) and lexical picks (`null` = abstain). The tier trainer
/// compares against these case by case.
fn write_decisions(cases: &[Case], runs: &[FoldRun], vi: usize, path: &PathBuf) {
    let mut s = String::new();
    for (k, run) in runs.iter().enumerate() {
        let (test, calib) = (k as u8, (k as u8 + 1) % FOLDS);
        let seen: BTreeSet<&str> = cases
            .iter()
            .filter(|c| c.fold != test && c.fold != calib)
            .map(|c| c.target.as_str())
            .collect();
        let shifts = &run.variants[vi].shifts;
        for (idx, c) in cases.iter().enumerate() {
            if c.fold != test || seen.contains(c.target.as_str()) {
                continue;
            }
            let scores = fold_scores(run, shifts, c);
            let line = serde_json::json!({
                "fold": k,
                "idx": idx,
                "target": c.target,
                "current": c.current,
                "builtin": decide(&scores).map(|x| x.0),
                "lexical": decide_lexical(&c.current, &c.options),
            });
            s.push_str(&line.to_string());
            s.push('\n');
        }
    }
    std::fs::write(path, s).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

/// A case's option scores under one fold's calibrated model, as the runtime computes them.
fn fold_scores(run: &FoldRun, shifts: &Shifts, c: &Case) -> Vec<f32> {
    let shift = shifts.of(&c.rule);
    c.x.iter()
        .map(|x| mean_score(&run.members, x) - shift)
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut data = Vec::new();
    let mut seed = 7u64;
    let mut per_name = 3usize;
    let mut force = false;
    let mut dump_tier: Option<PathBuf> = None;
    let mut decisions: Option<PathBuf> = None;
    let mut base_scores: Option<PathBuf> = None;
    let mut compare: Option<PathBuf> = None;
    let mut no_synthetic = false;
    let mut opts = TrainOpts {
        epochs: 40,
        seeds: 1,
        absent_weight: 1.0,
    };
    let mut ratios = vec![1.0f32];
    let mut max_shift = 4.0f32;
    let mut per_rule = vec![false];
    let mut out = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../ros2-safety-lint/src/assist/learned_weights.rs"
    ));
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().unwrap_or_default();
        match a.as_str() {
            "--data" => data.push(PathBuf::from(val())),
            "--epochs" => opts.epochs = val().parse().unwrap_or(opts.epochs),
            "--seed" => seed = val().parse().unwrap_or(seed),
            "--seeds" => opts.seeds = val().parse().unwrap_or(opts.seeds),
            "--absent-weight" => opts.absent_weight = val().parse().unwrap_or(opts.absent_weight),
            "--per-name" => per_name = val().parse().unwrap_or(per_name),
            "--out" => out = PathBuf::from(val()),
            "--force" => force = true,
            "--dump-tier" => dump_tier = Some(PathBuf::from(val())),
            "--decisions" => decisions = Some(PathBuf::from(val())),
            "--base-scores" => base_scores = Some(PathBuf::from(val())),
            "--compare" => compare = Some(PathBuf::from(val())),
            "--no-synthetic" => no_synthetic = true,
            "--calib-ratio" => {
                ratios = val()
                    .split(',')
                    .filter_map(|r| r.trim().parse().ok())
                    .collect();
                if ratios.is_empty() {
                    ratios.push(1.0);
                }
            }
            "--max-shift" => max_shift = val().parse().unwrap_or(max_shift),
            "--per-rule-calib" => per_rule = vec![true],
            "--sweep-per-rule" => per_rule = vec![false, true],
            _ => {
                eprintln!(
                    "usage: rosfix-train [--data f.jsonl]... [--no-synthetic] [--calib-ratio R[,R...]] [--max-shift S] [--per-rule-calib | --sweep-per-rule] [--seeds N] [--absent-weight W] [--epochs N] [--seed N] [--per-name N] [--out file.rs] [--force] [--compare old_weights.rs] [--dump-tier f.jsonl] [--decisions f.jsonl] [--base-scores f.jsonl]"
                );
                std::process::exit(2);
            }
        }
    }
    let calibs: Vec<Calib> = per_rule
        .iter()
        .flat_map(|&p| {
            ratios.iter().map(move |&ratio| Calib {
                ratio,
                max_shift,
                per_rule: p,
            })
        })
        .collect();
    let mut rng = Rng(seed);
    let mut cases = if no_synthetic {
        Vec::new()
    } else {
        synthetic(&mut rng, per_name)
    };
    for d in &data {
        cases.extend(jsonl(d));
    }
    if let Some(p) = &dump_tier {
        let n = dump_tier_cases(&cases, p);
        eprintln!("wrote {n} cases for tier training to {}", p.display());
        return;
    }
    // Fold 0 is the shipped model; folds 1.. only measure how much the result depends on
    // which packages happen to be held out.
    let runs: Vec<FoldRun> = (0..FOLDS)
        .map(|k| {
            let mut fold_rng = if k == 0 {
                Rng(rng.0)
            } else {
                Rng(seed ^ (0x9e37_79b9 * k as u64))
            };
            run_fold(&cases, k, opts, &calibs, &mut fold_rng)
        })
        .collect();

    // Pooled result of every calibration setting; ship the one that passes the gate with
    // the most correct picks (fewest wrong edits on a tie).
    let pooled: Vec<Tally> = (0..calibs.len())
        .map(|vi| {
            let mut t = Tally::default();
            for r in &runs {
                t.add(
                    &r.variants[vi]
                        .result
                        .get("ALL")
                        .copied()
                        .unwrap_or_default(),
                );
            }
            t
        })
        .collect();
    let passes =
        |t: &Tally| t.learned[0] > t.lex[0] && Tally::wrong(t.learned) <= Tally::wrong(t.lex);
    println!(
        "Calibration settings ({} members, absent weight {}, pooled over {FOLDS} folds):\n",
        opts.seeds, opts.absent_weight
    );
    println!(
        "| ratio | per rule | correct | wrong | lexical correct | lexical wrong | gate |\n|---:|---|---:|---:|---:|---:|---|"
    );
    for (o, t) in calibs.iter().zip(&pooled) {
        println!(
            "| {} | {} | {} | {} | {} | {} | {} |",
            o.ratio,
            if o.per_rule { "yes" } else { "no" },
            t.learned[0],
            Tally::wrong(t.learned),
            t.lex[0],
            Tally::wrong(t.lex),
            if passes(t) { "passes" } else { "fails" }
        );
    }
    let vi = (0..calibs.len())
        .filter(|&i| passes(&pooled[i]))
        .max_by_key(|&i| {
            (
                pooled[i].learned[0],
                std::cmp::Reverse(Tally::wrong(pooled[i].learned)),
            )
        })
        .unwrap_or(0);
    let chosen = calibs[vi];
    let total = pooled[vi];
    println!(
        "\nchosen: ratio {}, per-rule {}\n",
        chosen.ratio, chosen.per_rule
    );

    let shipped = &runs[0];
    let sv = &shipped.variants[vi];
    eprintln!(
        "fold 0: {} training, {} calibration, {} held-out cases (disjoint packages; {} held-out \
         cases share their name with training and are excluded), calibration shift -{:.1} {:?}",
        shipped.n_train,
        shipped.n_calib,
        shipped.n_test,
        shipped.n_test_leaked,
        sv.shifts.default,
        sv.shifts.rules
    );

    println!(
        "Held-out packages, name-disjoint (fold 0) — correct / abstained / wrong (for \"absent\" cases abstaining is correct, any pick is wrong):\n"
    );
    println!("| case | n | lexical | learned |\n|---|---:|---|---|");
    let f = |a: [usize; 3]| format!("{} / {} / {}", a[0], a[1], a[2]);
    for (op, t) in &sv.result {
        println!("| {op} | {} | {} | {} |", t.n, f(t.lex), f(t.learned));
    }
    let leaky = sv.leaky.get("ALL").copied().unwrap_or_default();
    println!(
        "\nFor comparison, package-disjoint only (names shared with training kept): n {}, lexical {}, learned {}",
        leaky.n,
        f(leaky.lex),
        f(leaky.learned)
    );

    if let Some(p) = &compare {
        // An earlier single model on fold 0's held-out cases, with its own built-in shift.
        // Fair only if that model never trained on fold 0 (the synthetic-only model did not).
        match parse_old_weights(p) {
            Some(old) => {
                let calib = 1 % FOLDS;
                let seen: BTreeSet<&str> = cases
                    .iter()
                    .filter(|c| c.fold != 0 && c.fold != calib)
                    .map(|c| c.target.as_str())
                    .collect();
                let set = Scored::new(
                    cases
                        .iter()
                        .filter(|c| c.fold == 0 && !seen.contains(c.target.as_str()))
                        .collect(),
                    std::slice::from_ref(&old),
                );
                let r = set.evaluate(&Shifts::default());
                println!(
                    "\nEarlier model ({}) on the same fold-0 held-out cases:\n",
                    p.display()
                );
                println!("| case | n | lexical | earlier | this |\n|---|---:|---|---|---|");
                for key in ["ALL (answer offered)", "ALL (answer absent)", "ALL"] {
                    let (a, b) = (
                        r.get(key).copied().unwrap_or_default(),
                        sv.result.get(key).copied().unwrap_or_default(),
                    );
                    println!(
                        "| {key} | {} | {} | {} | {} |",
                        a.n,
                        f(a.lex),
                        f(a.learned),
                        f(b.learned)
                    );
                }
            }
            None => eprintln!(
                "--compare: {} is not a {N_HIDDEN}-hidden single model",
                p.display()
            ),
        }
    }

    // Cross-validation over package folds, name-disjoint, as rates per held-out case.
    println!("\n{FOLDS}-fold cross-validation (name-disjoint held-out cases):\n");
    println!(
        "| fold | n | lexical correct | learned correct | lexical wrong | learned wrong |\n|---|---:|---:|---:|---:|---:|"
    );
    let mut rates: [Vec<f64>; 4] = Default::default();
    for (k, r) in runs.iter().enumerate() {
        let t = r.variants[vi]
            .result
            .get("ALL")
            .copied()
            .unwrap_or_default();
        let n = t.n.max(1) as f64;
        let v = [
            t.lex[0] as f64 / n,
            t.learned[0] as f64 / n,
            t.lex[2] as f64 / n,
            t.learned[2] as f64 / n,
        ];
        println!(
            "| {k} | {} | {:.1}% | {:.1}% | {:.2}% | {:.2}% |",
            t.n,
            100.0 * v[0],
            100.0 * v[1],
            100.0 * v[2],
            100.0 * v[3]
        );
        for (dst, x) in rates.iter_mut().zip(v) {
            dst.push(x);
        }
    }
    let ms = |v: &[f64]| {
        let m = v.iter().sum::<f64>() / v.len() as f64;
        let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (v.len() as f64 - 1.0).max(1.0))
            .sqrt();
        format!("{:.1} ± {:.1}%", 100.0 * m, 100.0 * sd)
    };
    let summary = format!(
        "correct {} vs lexical {}, wrong {} vs lexical {}; pooled correct {} vs {}, wrong {} vs {}",
        ms(&rates[1]),
        ms(&rates[0]),
        ms(&rates[3]),
        ms(&rates[2]),
        total.learned[0],
        total.lex[0],
        Tally::wrong(total.learned),
        Tally::wrong(total.lex)
    );
    println!(
        "| mean ± sd | | {} | {} | {} | {} |",
        ms(&rates[0]),
        ms(&rates[1]),
        ms(&rates[2]),
        ms(&rates[3])
    );
    let n_members = shipped.members.len();
    println!(
        "| pooled | {} | {} | {} | {} | {} |",
        total.n,
        total.lex[0],
        total.learned[0],
        Tally::wrong(total.lex),
        Tally::wrong(total.learned)
    );
    // The ranker rosfix ships now, on the same pooled held-out cases. It may have trained on
    // some of them, so this flatters it; it is the bar a new model must not do worse than.
    let mut now = [0usize; 3];
    for k in 0..FOLDS {
        let calib = (k + 1) % FOLDS;
        let seen: BTreeSet<&str> = cases
            .iter()
            .filter(|c| c.fold != k && c.fold != calib)
            .map(|c| c.target.as_str())
            .collect();
        for c in cases
            .iter()
            .filter(|c| c.fold == k && !seen.contains(c.target.as_str()))
        {
            let scores =
                rosfix::assist::learned::builtin().score_all(&c.rule, &c.current, &c.options);
            now[judge(decide(&scores).map(|x| x.0), c.answer)] += 1;
        }
    }
    println!(
        "| shipped now | {} | | {} | | {} |",
        now.iter().sum::<usize>(),
        now[0],
        now[2]
    );
    println!(
        "\nmodel: {n_members} × ({NP} weights + {} normalisation constants) ({:.1} KB as f32)",
        2 * N_FEATURES,
        (n_members * (NP + 2 * N_FEATURES)) as f64 * 4.0 / 1024.0
    );

    if let Some(p) = &decisions {
        write_decisions(&cases, &runs, vi, p);
        eprintln!("wrote held-out decisions to {}", p.display());
    }
    if let Some(p) = &base_scores {
        // Every case's option scores under every fold's calibrated built-in model, so a tier
        // trained as a residual on fold k uses the fold-k model (never one that saw fold k).
        let mut s = String::new();
        for (k, run) in runs.iter().enumerate() {
            for (idx, c) in cases.iter().enumerate() {
                let scores = fold_scores(run, &run.variants[vi].shifts, c);
                s.push_str(
                    &serde_json::json!({"fold": k, "idx": idx, "scores": scores}).to_string(),
                );
                s.push('\n');
            }
        }
        std::fs::write(p, s).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        eprintln!("wrote built-in scores per fold to {}", p.display());
    }

    // Ship only if, over all folds' name-disjoint held-out cases, the learned ranker is right
    // more often AND makes no more wrong edits than the lexical one.
    if !passes(&total) && !force {
        eprintln!(
            "not written: across {FOLDS} folds the learned ranker does not beat the lexical ranker on name-disjoint held-out cases (use --force)"
        );
        std::process::exit(1);
    }
    let all = sv.result.get("ALL").copied().unwrap_or_default();
    let note = format!(
        "seed {seed} × {n_members} members, {} epochs, absent weight {}, calibration ratio {} (per rule: {}), fold 0: {} train / {} name-disjoint held-out cases; held-out correct {} vs lexical {}, wrong edits {} vs lexical {}\n\
         // {FOLDS}-fold CV (name-disjoint): {summary}",
        opts.epochs,
        opts.absent_weight,
        chosen.ratio,
        chosen.per_rule,
        shipped.n_train,
        all.n,
        all.learned[0],
        all.lex[0],
        all.learned[2],
        all.lex[2]
    );
    std::fs::write(&out, render(&shipped.members, &sv.shifts, &note))
        .unwrap_or_else(|e| panic!("{}: {e}", out.display()));
    eprintln!("wrote {}", out.display());
}
