//! rosfix-tier: data checks and training for the downloadable assist tiers.
//!
//! `rosfix-tier train` trains a tier on the `--dump-tier` cases with the protocol of
//! `rosfix-train`: per fold, train on three folds, calibrate the abstention offset on the
//! name-disjoint cases of the next fold, test on the name-disjoint cases of the fold. It scores
//! with the exported int8 model (what would ship) and compares, case by case, with the built-in
//! ranker's calibrated fold model (`rosfix-train --decisions`).
//!
//! `rosfix-tier stats CASES.jsonl MERGES.txt` reads the cases written by
//! `rosfix-train --dump-tier` and the tokenizer from `rosfix-model-bpe`, and reports per rule
//! how many cases there are, how long the inputs are in bytes and tokens, how many would be
//! truncated at each tier's context length, and whether any source context contains the
//! intended answer (it must not: the answer is the name the user failed to write; cases whose
//! written name is itself the target, `absent: unrelated name`, are not counted).

use rosfix::assist::registry::RANK_HEAD;
use rosfix::assist::{decide, decide_lexical};
use rosfix_model::train::{Adam, Example, Rng, SHARDS, TrainModel};
use rosfix_model::{Model, Tier, Tokenizer};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct TierCase {
    pub fold: u8,
    pub op: String,
    pub target: String,
    pub current: String,
    pub rule: String,
    pub options: Vec<String>,
    pub answer: Option<usize>,
    pub inputs: Vec<String>,
    /// Per option: does writing it fail `rosfix fix`'s re-analysis (the finding stays, or a
    /// new one appears)? Empty when the cases were generated without verification.
    pub fails_verify: Vec<bool>,
}

impl TierCase {
    /// Would `rosfix fix` refuse to write option `i` (known only for verified cases)?
    fn refused(&self, i: Option<usize>) -> bool {
        i.and_then(|i| self.fails_verify.get(i).copied())
            .unwrap_or(false)
    }
}

pub fn read_cases(path: &str) -> Vec<TierCase> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: serde_json::Value =
                serde_json::from_str(l).unwrap_or_else(|e| panic!("{path}: {e}"));
            let strs = |k: &str| -> Vec<String> {
                v[k].as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            TierCase {
                fold: v["fold"].as_u64().unwrap_or(0) as u8,
                op: v["op"].as_str().unwrap_or("").to_string(),
                target: v["target"].as_str().unwrap_or("").to_string(),
                current: v["current"].as_str().unwrap_or("").to_string(),
                rule: v["rule"].as_str().unwrap_or("").to_string(),
                options: strs("options"),
                answer: v["answer"].as_u64().map(|a| a as usize),
                inputs: strs("inputs"),
                fails_verify: v["verify"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|r| {
                                r["fixed"].as_bool() == Some(false)
                                    || r["new"].as_array().is_some_and(|n| !n.is_empty())
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        })
        .collect()
}

fn pct(v: &mut [usize], p: f64) -> usize {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn stats(cases: &[TierCase], tok: &Tokenizer) {
    let tiers = Tier::ALL;
    let mut by_rule: BTreeMap<&str, Vec<&TierCase>> = BTreeMap::new();
    for c in cases {
        by_rule.entry(c.rule.as_str()).or_default().push(c);
        by_rule.entry("ALL").or_default().push(c);
    }
    let ctx_names: Vec<String> = tiers
        .iter()
        .map(|t| format!("cut@{} ({})", t.config().ctx, t.name()))
        .collect();
    println!(
        "| rule | cases | answer offered | inputs | bytes mean / p95 | tokens mean / p95 / max | {} | context has answer |",
        ctx_names.join(" | ")
    );
    println!(
        "|---|---:|---:|---:|---|---|{}---:|",
        "---:|".repeat(tiers.len())
    );
    for (rule, cs) in &by_rule {
        let mut bytes = Vec::new();
        let mut toks = Vec::new();
        let mut leaks = 0usize;
        for c in cs {
            for inp in &c.inputs {
                bytes.push(inp.len());
                toks.push(tok.encode(inp, usize::MAX).len());
            }
            if let Some(ctx) = c.inputs.first().and_then(|s| s.split_once(" [CTX] ")) {
                let words = ctx
                    .1
                    .split(|ch: char| !(ch.is_alphanumeric() || ch == '_' || ch == '.'));
                if c.current != c.target && words.into_iter().any(|w| w == c.target) {
                    leaks += 1;
                }
            }
        }
        let n_in = toks.len().max(1);
        let mean = |v: &[usize]| v.iter().sum::<usize>() as f64 / v.len().max(1) as f64;
        let cut: Vec<String> = tiers
            .iter()
            .map(|t| {
                let c = toks
                    .iter()
                    .filter(|&&n| n > t.config().ctx as usize)
                    .count();
                format!("{:.1}%", 100.0 * c as f64 / n_in as f64)
            })
            .collect();
        let offered = cs.iter().filter(|c| c.answer.is_some()).count();
        let (bm, tm, tmax) = (
            mean(&bytes),
            mean(&toks),
            toks.iter().copied().max().unwrap_or(0),
        );
        println!(
            "| {rule} | {} | {:.1}% | {} | {bm:.0} / {} | {tm:.1} / {} / {tmax} | {} | {leaks} |",
            cs.len(),
            100.0 * offered as f64 / cs.len() as f64,
            toks.len(),
            pct(&mut bytes, 0.95),
            pct(&mut toks, 0.95),
            cut.join(" | ")
        );
    }
    let mut per_fold = [0usize; 5];
    for c in cases {
        per_fold[c.fold as usize % 5] += 1;
    }
    let mut ops: BTreeMap<&str, usize> = BTreeMap::new();
    for c in cases {
        *ops.entry(c.op.as_str()).or_default() += 1;
    }
    let bad = cases
        .iter()
        .filter(|c| {
            c.inputs.len() != c.options.len() || c.answer.is_some_and(|a| a >= c.options.len())
        })
        .count();
    println!("\ncases per fold: {per_fold:?}; malformed cases: {bad}");
    println!("cases per corruption: {ops:?}");
}

// ---------------------------------------------------------------------------- training

/// 0 correct, 1 abstained, 2 wrong edit: the same judgement as `rosfix-train`.
fn judge(pick: Option<usize>, answer: Option<usize>) -> usize {
    match (pick, answer) {
        (Some(p), Some(a)) if p == a => 0,
        (None, _) => 1,
        _ => 2,
    }
}

/// Scores of every case's options under the int8 runtime model, on [`SHARDS`] threads.
fn score_all(model: &Model, cases: &[&TierCase]) -> Vec<Vec<f32>> {
    let part = cases.len().div_ceil(SHARDS).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = cases
            .chunks(part)
            .map(|chunk| {
                s.spawn(move || {
                    chunk
                        .iter()
                        .map(|c| {
                            c.inputs
                                .iter()
                                .map(|t| model.score(RANK_HEAD, t).expect("rank head"))
                                .collect()
                        })
                        .collect::<Vec<Vec<f32>>>()
                })
            })
            .collect();
        hs.into_iter()
            .flat_map(|h| h.join().expect("scoring thread"))
            .collect()
    })
}

fn pick(scores: &[f32], shift: f32) -> Option<usize> {
    let s: Vec<f32> = scores.iter().map(|x| x - shift).collect();
    decide(&s).map(|x| x.0)
}

/// The deferring decision: whatever the built-in ranker decides when it picks an option;
/// only when it abstains, the tier's pick (built-in plus residual scores, lowered by `shift`).
/// The tier can then add correct edits but never undo one of the built-in ranker's.
fn pick_deferring(base: &[f32], combined: &[f32], shift: f32) -> Option<usize> {
    decide(base).map(|x| x.0).or_else(|| pick(combined, shift))
}

/// The smallest shift of at least 0 (most tier picks) at which the deferring decision makes no more wrong
/// edits on the calibration cases than the built-in ranker alone; infinity (the tier never
/// picks) if none does.
fn calibrate_deferring(answers: &[Option<usize>], base: &[Vec<f32>], combined: &[Vec<f32>]) -> f32 {
    let wrong = |f: &dyn Fn(usize) -> Option<usize>| {
        answers
            .iter()
            .enumerate()
            .filter(|(i, a)| judge(f(*i), **a) == 2)
            .count()
    };
    let builtin_wrong = wrong(&|i| decide(&base[i]).map(|x| x.0));
    // Never below 0: a calibration set without tier picks is no evidence that a bolder tier
    // would be safe (fold 4 of the nano pilot went to -0.9 and made 2 more wrong edits).
    (0..=80)
        .map(|k| k as f32 * 0.1)
        .find(|&shift| wrong(&|i| pick_deferring(&base[i], &combined[i], shift)) <= builtin_wrong)
        .unwrap_or(f32::INFINITY)
}

/// Training cases (all folds but `test` and the next), and the calibration (fold `test + 1`)
/// and test (fold `test`) cases whose target name does not occur in training.
#[allow(clippy::type_complexity)]
fn split(
    cases: &[TierCase],
    test: u8,
) -> (
    Vec<(usize, &TierCase)>,
    Vec<(usize, &TierCase)>,
    Vec<(usize, &TierCase)>,
) {
    let calib = (test + 1) % FOLDS;
    let train: Vec<(usize, &TierCase)> = cases
        .iter()
        .enumerate()
        .filter(|(_, c)| c.fold != test && c.fold != calib)
        .collect();
    let seen: BTreeSet<&str> = train.iter().map(|c| c.1.target.as_str()).collect();
    let unseen = |f: u8| -> Vec<(usize, &TierCase)> {
        cases
            .iter()
            .enumerate()
            .filter(|(_, c)| c.fold == f && !seen.contains(c.target.as_str()))
            .collect()
    };
    let (calib_set, test_set) = (unseen(calib), unseen(test));
    (train, calib_set, test_set)
}

/// Re-evaluates trained residual fold models (`<tier>_residual_fold<k>.rfm` in `dir`) with the
/// deferring decision, calibrated on each fold's calibration cases. Scores only, no training.
fn eval_deferring<'a>(
    cases: &'a [TierCase],
    builtin: &BTreeMap<usize, Decision>,
    base: &BaseScores,
    tier: Tier,
    folds: &[u8],
    dir: &Path,
) {
    let (mut tot_t, mut tot_b) = ([0usize; 3], [0usize; 3]);
    let mut per_fold = Vec::new();
    for &test in folds {
        let path = dir.join(format!("{}_residual_fold{test}.rfm", tier.name()));
        let (model, sha) =
            rosfix_model::format::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let (_, calib_set, test_set) = split(cases, test);
        let base_of = |idx: usize| -> Vec<f32> {
            base.get(&(test, idx))
                .cloned()
                .unwrap_or_else(|| panic!("no base scores for fold {test} case {idx}"))
        };
        let scored =
            |set: &[(usize, &'a TierCase)]| -> (Vec<&'a TierCase>, Vec<Vec<f32>>, Vec<Vec<f32>>) {
                let cs: Vec<&TierCase> = set.iter().map(|x| x.1).collect();
                let b: Vec<Vec<f32>> = set.iter().map(|x| base_of(x.0)).collect();
                let combined = add_base(score_all(&model, &cs), b.iter().cloned());
                (cs, b, combined)
            };
        let (cal_cases, cal_base, cal_comb) = scored(&calib_set);
        let cal_answers: Vec<Option<usize>> = cal_cases.iter().map(|c| c.answer).collect();
        let shift = calibrate_deferring(&cal_answers, &cal_base, &cal_comb);
        let (test_cases, test_base, test_comb) = scored(&test_set);
        // Every scored case, for studying decision rules without scoring again.
        let dump = dir.join(format!("{}_deferring_scores_fold{test}.jsonl", tier.name()));
        let mut lines = String::new();
        for (set, (set_cases, (bs, cs))) in [
            ("calib", (&calib_set, (&cal_base, &cal_comb))),
            ("test", (&test_set, (&test_base, &test_comb))),
        ] {
            for (((idx, c), b), s) in set_cases.iter().zip(bs).zip(cs) {
                lines += &serde_json::json!({"fold": test, "set": set, "idx": idx, "rule": c.rule,
                    "answer": c.answer, "builtin": builtin.get(idx).and_then(|d| d.builtin),
                    "base": b, "combined": s})
                .to_string();
                lines.push('\n');
            }
        }
        std::fs::write(&dump, lines).unwrap_or_else(|e| panic!("{}: {e}", dump.display()));
        let (mut t, mut b) = ([0usize; 3], [0usize; 3]);
        let mut disagree = 0usize;
        for (i, ((idx, c), _)) in test_set.iter().zip(&test_cases).enumerate() {
            let d = &builtin[idx];
            assert!(
                d.fold == test && d.target == c.target,
                "decisions do not match case {idx}"
            );
            disagree += usize::from(decide(&test_base[i]).map(|x| x.0) != d.builtin);
            t[judge(
                pick_deferring(&test_base[i], &test_comb[i], shift),
                c.answer,
            )] += 1;
            b[judge(d.builtin, c.answer)] += 1;
        }
        for k in 0..3 {
            tot_t[k] += t[k];
            tot_b[k] += b[k];
        }
        let pass = t[0] >= b[0] && t[2] <= b[2];
        eprintln!(
            "fold {test}: deferring {t:?} builtin {b:?} (correct/abstained/wrong), shift {shift:.1}, {disagree} base/decision mismatches, {}",
            if pass { "not worse" } else { "WORSE" }
        );
        per_fold.push(serde_json::json!({
            "fold": test, "file": path.display().to_string(), "sha256": sha, "shift": shift,
            "n": test_set.len(), "n_calib": cal_cases.len(), "deferring_cwa": t, "builtin_cwa": b,
            "base_decision_mismatches": disagree, "not_worse": pass,
            "strictly_better": pass && (t[0] > b[0] || t[2] < b[2]),
        }));
    }
    eprintln!("all folds: deferring {tot_t:?} builtin {tot_b:?}");
    println!(
        "{}",
        serde_json::json!({"tier": tier.name(), "mode": "deferring", "folds": per_fold,
            "deferring_cwa": tot_t, "builtin_cwa": tot_b})
    );
}

// ---------------------------------------------------------------------------- report

/// One scored case from `<tier>_deferring_scores_fold<k>.jsonl` (written by `eval`).
struct Scored {
    fold: u8,
    test: bool,
    answer: Option<usize>,
    base: Vec<f32>,
    combined: Vec<f32>,
}

fn read_scored(path: &Path) -> Vec<Scored> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let floats = |v: &serde_json::Value| -> Vec<f32> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_f64())
                    .map(|x| x as f32)
                    .collect()
            })
            .unwrap_or_default()
    };
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: serde_json::Value =
                serde_json::from_str(l).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            Scored {
                fold: v["fold"].as_u64().unwrap_or(0) as u8,
                test: v["set"] == "test",
                answer: v["answer"].as_u64().map(|a| a as usize),
                base: floats(&v["base"]),
                combined: floats(&v["combined"]),
            }
        })
        .collect()
}

/// The benchmark metrics of one decision rule over held-out cases.
#[derive(Default, Clone)]
struct Metrics {
    n: usize,
    offered: usize,
    absent: usize,
    top1: usize,
    top3: usize,
    rr: f64,
    cwa: [usize; 3],
    abstained_absent: usize,
    /// (confidence, correct) of the top choice including "none of these", for ECE.
    conf: Vec<(f32, bool)>,
}

impl Metrics {
    /// `rank`: the scores the options are ranked by; `decision`: the pick that would be applied;
    /// `shift`: subtracted from `rank` before the confidence (softmax with "none of these").
    fn add(&mut self, rank: &[f32], decision: Option<usize>, answer: Option<usize>, shift: f32) {
        self.n += 1;
        match answer {
            Some(a) => {
                self.offered += 1;
                // Rank of the answer: options scoring higher, ties broken by order (as argmax).
                let r = rank
                    .iter()
                    .enumerate()
                    .filter(|&(j, &s)| s > rank[a] || (s == rank[a] && j < a))
                    .count();
                self.top1 += usize::from(r == 0);
                self.top3 += usize::from(r < 3);
                self.rr += 1.0 / (r + 1) as f64;
            }
            None => self.absent += 1,
        }
        let j = judge(decision, answer);
        self.cwa[j] += 1;
        self.abstained_absent += usize::from(answer.is_none() && j == 1);
        let mut with_none: Vec<f32> = rank.iter().map(|x| x - shift).collect();
        with_none.push(rosfix::assist::NONE_SCORE);
        let p = rosfix::assist::softmax(&with_none);
        let (best, pb) =
            p.iter().enumerate().fold(
                (0, f32::NEG_INFINITY),
                |acc, (i, &v)| if v > acc.1 { (i, v) } else { acc },
            );
        let top = (best < rank.len()).then_some(best);
        self.conf.push((pb, top == answer));
    }

    /// Expected calibration error over 10 equal-width confidence bins.
    fn ece(&self) -> f64 {
        let mut bins = [(0usize, 0f64, 0f64); 10];
        for &(c, ok) in &self.conf {
            let b = &mut bins[((c * 10.0) as usize).min(9)];
            b.0 += 1;
            b.1 += c as f64;
            b.2 += f64::from(u8::from(ok));
        }
        let n = self.conf.len().max(1) as f64;
        bins.iter()
            .filter(|b| b.0 > 0)
            .map(|b| (b.0 as f64 / n) * ((b.1 - b.2) / b.0 as f64).abs())
            .sum()
    }

    fn json(&self) -> serde_json::Value {
        let r = |a: usize, b: usize| {
            if b == 0 {
                serde_json::Value::Null
            } else {
                (a as f64 / b as f64).into()
            }
        };
        let picks = self.cwa[0] + self.cwa[2];
        serde_json::json!({
            "cases": self.n, "answer_offered": self.offered, "answer_absent": self.absent,
            "correct_abstained_wrong": self.cwa,
            "top1": r(self.top1, self.offered), "top3": r(self.top3, self.offered),
            "mrr": if self.offered == 0 { serde_json::Value::Null } else { (self.rr / self.offered as f64).into() },
            "precision": r(self.cwa[0], picks), "recall": r(self.cwa[0], self.offered),
            "false_repair_rate": r(self.cwa[2], self.n), "selective_risk": r(self.cwa[2], picks),
            "coverage": r(picks, self.n), "abstention_rate": r(self.cwa[1], self.n),
            "abstained_when_absent": r(self.abstained_absent, self.absent),
            "ece": self.ece(),
        })
    }
}

/// Benchmark report of the built-in ranker and a tier (deferring to the built-in ranker) on
/// the held-out cases scored by `eval`: ranking quality, decisions, calibration, per fold and
/// in total. The tier's shift is re-calibrated from the calibration cases in the same files.
fn report(dir: &Path, tier: Tier) {
    let mut folds = Vec::new();
    let (mut all_b, mut all_t) = (Metrics::default(), Metrics::default());
    for k in 0..FOLDS {
        let path = dir.join(format!("{}_deferring_scores_fold{k}.jsonl", tier.name()));
        if !path.exists() {
            continue;
        }
        let rows = read_scored(&path);
        let (cal, test): (Vec<&Scored>, Vec<&Scored>) = rows.iter().partition(|r| !r.test);
        let answers: Vec<Option<usize>> = cal.iter().map(|r| r.answer).collect();
        let cb: Vec<Vec<f32>> = cal.iter().map(|r| r.base.clone()).collect();
        let cc: Vec<Vec<f32>> = cal.iter().map(|r| r.combined.clone()).collect();
        let shift = calibrate_deferring(&answers, &cb, &cc);
        let (mut b, mut t) = (Metrics::default(), Metrics::default());
        for r in &test {
            assert_eq!(r.fold, k, "{}: case of fold {}", path.display(), r.fold);
            let bd = decide(&r.base).map(|x| x.0);
            b.add(&r.base, bd, r.answer, 0.0);
            t.add(
                &r.combined,
                pick_deferring(&r.base, &r.combined, shift),
                r.answer,
                shift,
            );
        }
        for (m, all) in [(&b, &mut all_b), (&t, &mut all_t)] {
            all.n += m.n;
            all.offered += m.offered;
            all.absent += m.absent;
            all.top1 += m.top1;
            all.top3 += m.top3;
            all.rr += m.rr;
            all.abstained_absent += m.abstained_absent;
            all.conf.extend(m.conf.iter().copied());
            for i in 0..3 {
                all.cwa[i] += m.cwa[i];
            }
        }
        let pass = t.cwa[0] >= b.cwa[0] && t.cwa[2] <= b.cwa[2];
        folds.push(
            serde_json::json!({"fold": k, "shift": shift, "builtin": b.json(),
            "tier": t.json(), "gate_not_worse": pass,
            "gate_strictly_better": pass && (t.cwa[0] > b.cwa[0] || t.cwa[2] < b.cwa[2])}),
        );
    }
    assert!(
        !folds.is_empty(),
        "no {}_deferring_scores_fold*.jsonl in {}",
        tier.name(),
        dir.display()
    );
    println!(
        "{}",
        serde_json::json!({"tier": tier.name(), "mode": "deferring", "folds": folds,
            "all": {"builtin": all_b.json(), "tier": all_t.json()}})
    );
}

struct Opts {
    tier: Tier,
    epochs: usize,
    batch: usize,
    lr: f32,
    seed: u64,
    max_steps: usize,
    /// Loss weight of cases whose right answer is not among the options.
    absent_weight: f32,
    /// Pretrained encoder (from rosfix-model-pretrain) every fold starts from.
    init: Option<TrainModel>,
    /// Fold models already trained elsewhere (`<tier>_<kind>_fold<k>.f32`, from the GPU
    /// trainer in research/gpu on the cases `rosfix-tier dump` wrote): loaded instead of
    /// training, then exported, calibrated and tested exactly like a model trained here.
    trained: Option<PathBuf>,
}

/// Trains on all folds but `test` and `test + 1`, calibrates on the name-disjoint cases of
/// `test + 1`, evaluates on the name-disjoint cases of `test`, exactly like `rosfix-train`.
fn run_fold(
    cases: &[TierCase],
    builtin: &BTreeMap<usize, Decision>,
    base: Option<&BaseScores>,
    tok: &Tokenizer,
    test: u8,
    o: &Opts,
    out: &Path,
) -> serde_json::Value {
    let (train, calib_set, test_set) = split(cases, test);
    // Residual mode: the built-in ranker's fold-`test` model scores, added to the tier's.
    let base_of = |idx: usize| -> Vec<f32> {
        base.map(|b| {
            b.get(&(test, idx))
                .cloned()
                .unwrap_or_else(|| panic!("no base scores for fold {test} case {idx}"))
        })
        .unwrap_or_default()
    };
    let cfg = o.tier.config();
    let ctx = cfg.ctx as usize;
    let data: Vec<Example> = train
        .iter()
        .map(|(idx, c)| Example {
            inputs: c.inputs.iter().map(|t| tok.encode(t, ctx)).collect(),
            base: base_of(*idx),
            answer: c.answer,
            // "None of these" cases count more: wrong edits there are what the gate forbids.
            weight: if c.answer.is_none() {
                o.absent_weight
            } else {
                1.0
            },
        })
        .collect();
    let mut m = TrainModel::init(o.tier.name(), cfg, &[RANK_HEAD], o.seed ^ u64::from(test));
    if let Some(enc) = &o.init {
        m.copy_encoder_from(enc)
            .unwrap_or_else(|e| panic!("--init: {e}"));
    }
    let head = m.head_index(RANK_HEAD).expect("rank head");
    if base.is_some() {
        // Start exactly at the built-in ranker: the residual is 0 until training moves it.
        m.heads[head].w.w.iter_mut().for_each(|w| *w = 0.0);
    }
    let kind = if base.is_some() { "residual" } else { "plain" };
    let (train_secs, step, log) = match &o.trained {
        Some(dir) => {
            let p = dir.join(format!("{}_{kind}_fold{test}.f32", o.tier.name()));
            let t = TrainModel::load_f32(&p).unwrap_or_else(|e| panic!("--trained: {e}"));
            assert!(
                t.config == cfg && t.head_index(RANK_HEAD).is_some(),
                "{}: not a {} model with the {RANK_HEAD} head",
                p.display(),
                o.tier.name()
            );
            m = t;
            // The trainer's own record (steps, seconds, losses), if it wrote one.
            let side: serde_json::Value = std::fs::read_to_string(p.with_extension("json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            eprintln!(
                "fold {test}: loaded {} ({} train cases here)",
                p.display(),
                data.len()
            );
            (
                side["train_seconds"].as_f64().unwrap_or(0.0),
                side["steps"].as_u64().unwrap_or(0) as usize,
                side["epochs"].as_array().cloned().unwrap_or_default(),
            )
        }
        None => {
            let steps_per_epoch = data.len().div_ceil(o.batch);
            let total = (steps_per_epoch * o.epochs).min(o.max_steps);
            let warmup = (total / 20).max(1);
            eprintln!(
                "fold {test}: {} train / {} calibration / {} test cases; {total} steps of {}",
                data.len(),
                calib_set.len(),
                test_set.len(),
                o.batch
            );
            let t0 = Instant::now();
            let mut rng = Rng(o.seed.wrapping_mul(31) ^ u64::from(test) ^ 0x5eed);
            let mut order: Vec<usize> = (0..data.len()).collect();
            let mut step = 0usize;
            let mut log = Vec::new();
            'outer: for epoch in 0..o.epochs {
                for i in (1..order.len()).rev() {
                    order.swap(i, rng.below(i + 1));
                }
                let (mut sum, mut n) = (0.0f64, 0usize);
                for chunk in order.chunks(o.batch) {
                    if step >= total {
                        break 'outer;
                    }
                    // Linear warm-up, then linear decay to a tenth.
                    let lr = if step < warmup {
                        o.lr * (step + 1) as f32 / warmup as f32
                    } else {
                        let t = (step - warmup) as f32 / (total - warmup).max(1) as f32;
                        o.lr * (1.0 - 0.9 * t)
                    };
                    let opt = Adam {
                        lr,
                        ..Adam::default()
                    };
                    let batch: Vec<Example> = chunk.iter().map(|&i| data[i].clone()).collect();
                    sum += f64::from(m.train_step(head, &batch, &opt));
                    n += batch.len();
                    step += 1;
                    if step.is_multiple_of(50) || step == total {
                        let s = t0.elapsed().as_secs_f64();
                        eprintln!(
                            "  fold {test} epoch {epoch} step {step}/{total}: loss {:.4}, {:.2} s/step, {:.0} s",
                            sum / n.max(1) as f64,
                            s / step as f64,
                            s
                        );
                    }
                }
                log.push(serde_json::json!({"epoch": epoch, "loss": sum / n.max(1) as f64}));
            }
            (t0.elapsed().as_secs_f64(), step, log)
        }
    };
    let meta = serde_json::json!({
        "tier": o.tier.name(), "fold": test, "seed": o.seed, "steps": step, "batch": o.batch,
        "lr": o.lr, "absent_weight": o.absent_weight, "train_cases": data.len(), "residual_on": if base.is_some() { "builtin" } else { "" },
        "pretrained": o.init.is_some(), "trained_elsewhere": o.trained.is_some(),
    });
    let mut model = m.export(tok.clone(), &meta.to_string());

    // Calibration: lower all scores until no more wrong edits than the lexical ranker.
    let cal_cases: Vec<&TierCase> = calib_set.iter().map(|x| x.1).collect();
    let cal_scores = add_base(
        score_all(&model, &cal_cases),
        calib_set.iter().map(|x| base_of(x.0)),
    );
    let lex_wrong = cal_cases
        .iter()
        .filter(|c| judge(decide_lexical(&c.current, &c.options), c.answer) == 2)
        .count();
    let mut shift = 0.0f32;
    for k in 0..=40 {
        shift = k as f32 * 0.1;
        let wrong = cal_cases
            .iter()
            .zip(&cal_scores)
            .filter(|(c, s)| judge(pick(s, shift), c.answer) == 2)
            .count();
        if wrong <= lex_wrong {
            break;
        }
    }
    let h = model
        .heads
        .iter_mut()
        .find(|h| h.name == RANK_HEAD)
        .expect("rank head");
    h.b -= shift;

    // Held-out test, case by case against the built-in ranker's fold model.
    let test_cases: Vec<&TierCase> = test_set.iter().map(|x| x.1).collect();
    let scores = add_base(
        score_all(&model, &test_cases),
        test_set.iter().map(|x| base_of(x.0)),
    );
    let (mut tier, mut bi, mut lex) = ([0usize; 3], [0usize; 3], [0usize; 3]);
    let (mut tier_only, mut builtin_only) = (0usize, 0usize);
    // Wrong edits that `rosfix fix`'s re-analysis would refuse to write (verified cases only).
    let (mut tier_refused, mut builtin_refused, mut verified) = (0usize, 0usize, 0usize);
    for ((idx, c), s) in test_set.iter().zip(&scores) {
        let d = builtin.get(idx).unwrap_or_else(|| {
            panic!("no built-in decision for case {idx}: run rosfix-train --decisions with the arguments used for --dump-tier")
        });
        assert!(
            d.fold == test && d.target == c.target && d.current == c.current,
            "decisions file does not match the cases (case {idx})"
        );
        let tp = pick(s, 0.0);
        let t = judge(tp, c.answer);
        let b = judge(d.builtin, c.answer);
        verified += usize::from(!c.fails_verify.is_empty());
        tier_refused += usize::from(t == 2 && c.refused(tp));
        builtin_refused += usize::from(b == 2 && c.refused(d.builtin));
        tier[t] += 1;
        bi[b] += 1;
        lex[judge(d.lexical, c.answer)] += 1;
        tier_only += usize::from(t == 0 && b != 0);
        builtin_only += usize::from(b == 0 && t != 0);
    }
    let n_builtin = builtin.values().filter(|d| d.fold == test).count();
    assert_eq!(
        n_builtin,
        test_set.len(),
        "held-out sets differ from rosfix-train's"
    );
    let path = out.join(format!("{}_{kind}_fold{test}.rfm", o.tier.name()));
    let sha = rosfix_model::format::save(&path, &model)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let r = serde_json::json!({
        "tier": o.tier.name(), "fold": test, "residual": base.is_some(), "n": test_set.len(), "n_calib": cal_cases.len(),
        "train_cases": data.len(), "steps": step, "train_seconds": train_secs, "shift": shift,
        "tier_cwa": tier, "builtin_cwa": bi, "lexical_cwa": lex,
        "tier_only_correct": tier_only, "builtin_only_correct": builtin_only,
        "verified_cases": verified, "tier_wrong_refused_by_verify": tier_refused, "builtin_wrong_refused_by_verify": builtin_refused,
        "epochs": log, "file": path.display().to_string(), "sha256": sha,
    });
    eprintln!(
        "fold {test}: tier {tier:?} builtin {bi:?} lexical {lex:?} (correct/abstained/wrong), shift {shift:.1}, {train_secs:.0} s; wrong edits verification would refuse: tier {tier_refused}, builtin {builtin_refused} ({verified} verified cases)"
    );
    r
}

type BaseScores = BTreeMap<(u8, usize), Vec<f32>>;

/// Writes what the GPU trainer (research/gpu) needs: every case's token ids at the tier's
/// context length, once (`cases.jsonl`), and per fold the training cases of [`split`], with the
/// built-in ranker's scores when training residuals (`fold<k>.json`). These are the ids
/// `run_fold` trains on, so the GPU trains the same model this binary would, up to the order
/// of floating-point sums. `rosfix-tier train --trained DIR` then tests what it wrote.
fn dump(
    cases: &[TierCase],
    base: Option<&BaseScores>,
    tok: &Tokenizer,
    tier: Tier,
    folds: &[u8],
    out: &Path,
) {
    let cfg = tier.config();
    let ctx = cfg.ctx as usize;
    let create = |name: &str| {
        let p = out.join(name);
        std::io::BufWriter::new(
            std::fs::File::create(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
        )
    };
    let mut f = create("cases.jsonl");
    let mut tokens = 0usize;
    for (idx, c) in cases.iter().enumerate() {
        let inputs: Vec<Vec<u32>> = c.inputs.iter().map(|t| tok.encode(t, ctx)).collect();
        tokens += inputs.iter().map(Vec::len).sum::<usize>();
        let line =
            serde_json::json!({"idx": idx, "fold": c.fold, "answer": c.answer, "inputs": inputs});
        writeln!(f, "{line}").expect("write cases.jsonl");
    }
    f.flush().expect("write cases.jsonl");
    for &k in folds {
        let (train, _, _) = split(cases, k);
        let idx: Vec<usize> = train.iter().map(|x| x.0).collect();
        let base_of: serde_json::Map<String, serde_json::Value> = match base {
            Some(b) => idx
                .iter()
                .map(|i| {
                    let s = b
                        .get(&(k, *i))
                        .unwrap_or_else(|| panic!("no base scores for fold {k} case {i}"));
                    (i.to_string(), serde_json::json!(s))
                })
                .collect(),
            None => serde_json::Map::new(),
        };
        let mut f = create(&format!("fold{k}.json"));
        let v = serde_json::json!({"fold": k, "train": idx, "base": base_of});
        writeln!(f, "{v}").expect("write fold file");
        eprintln!("fold {k}: {} training cases", idx.len());
    }
    let meta = serde_json::json!({
        "format": 1, "tier": tier.name(), "head": RANK_HEAD, "residual": base.is_some(),
        "config": {"vocab": cfg.vocab, "d": cfg.d, "layers": cfg.layers, "heads": cfg.heads, "ffn": cfg.ffn, "ctx": cfg.ctx},
        "cases": cases.len(), "tokens": tokens, "folds": folds,
    });
    let mut f = create("meta.json");
    writeln!(f, "{meta}").expect("write meta.json");
    eprintln!(
        "{} cases ({tokens} tokens) written to {}",
        cases.len(),
        out.display()
    );
}

fn add_base(scores: Vec<Vec<f32>>, base: impl Iterator<Item = Vec<f32>>) -> Vec<Vec<f32>> {
    scores
        .into_iter()
        .zip(base)
        .map(|(s, b)| {
            s.iter()
                .enumerate()
                .map(|(j, x)| x + b.get(j).copied().unwrap_or(0.0))
                .collect()
        })
        .collect()
}

fn read_base(path: &str) -> BaseScores {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: serde_json::Value =
                serde_json::from_str(l).unwrap_or_else(|e| panic!("{path}: {e}"));
            let s = v["scores"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_f64().map(|f| f as f32))
                        .collect()
                })
                .unwrap_or_default();
            (
                (
                    v["fold"].as_u64().unwrap_or(0) as u8,
                    v["idx"].as_u64().unwrap_or(0) as usize,
                ),
                s,
            )
        })
        .collect()
}

pub struct Decision {
    fold: u8,
    target: String,
    current: String,
    builtin: Option<usize>,
    lexical: Option<usize>,
}

fn read_decisions(path: &str) -> BTreeMap<usize, Decision> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let v: serde_json::Value =
                serde_json::from_str(l).unwrap_or_else(|e| panic!("{path}: {e}"));
            let idx = v["idx"].as_u64().expect("idx") as usize;
            let d = Decision {
                fold: v["fold"].as_u64().unwrap_or(0) as u8,
                target: v["target"].as_str().unwrap_or("").to_string(),
                current: v["current"].as_str().unwrap_or("").to_string(),
                builtin: v["builtin"].as_u64().map(|x| x as usize),
                lexical: v["lexical"].as_u64().map(|x| x as usize),
            };
            (idx, d)
        })
        .collect()
}

const FOLDS: u8 = 5;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: rosfix-tier stats CASES.jsonl MERGES.txt\n       rosfix-tier train --cases CASES.jsonl --merges MERGES.txt --decisions HELD_OUT.jsonl --out DIR [--tier nano] [--folds 0,1,2,3,4] [--epochs N] [--batch N] [--lr X] [--seed N] [--max-steps N] [--base-scores SCORES.jsonl] [--absent-weight X] [--init ENCODER.f32]\n       rosfix-tier eval --cases CASES.jsonl --merges MERGES.txt --decisions HELD_OUT.jsonl --base-scores SCORES.jsonl --models DIR [--tier nano] [--folds 0,1,2,3,4]\n       rosfix-tier report --models DIR [--tier nano]   (benchmark metrics from the scores `eval` wrote)\n       rosfix-tier dump --cases CASES.jsonl --merges MERGES.txt --out DIR [--tier large] [--folds 0,1,2,3,4] [--base-scores SCORES.jsonl]   (token ids for the GPU trainer in research/gpu)\n       train ... --trained DIR   (test the fold models the GPU trainer wrote instead of training here)";
    let load_tok = |merges: &str| {
        let text = std::fs::read_to_string(merges).unwrap_or_else(|e| panic!("{merges}: {e}"));
        Tokenizer::from_text(&text).unwrap_or_else(|e| panic!("{merges}: {e}"))
    };
    match args.first().map(String::as_str) {
        Some("stats") if args.len() == 3 => stats(&read_cases(&args[1]), &load_tok(&args[2])),
        Some("report") => {
            let kv: BTreeMap<&str, &str> = args[1..]
                .chunks(2)
                .filter_map(|p| Some((p[0].trim_start_matches("--"), p.get(1)?.as_str())))
                .collect();
            let (Some(dir), Some(tier)) = (
                kv.get("models"),
                Tier::parse(kv.get("tier").copied().unwrap_or("nano")),
            ) else {
                eprintln!("{usage}");
                std::process::exit(2);
            };
            report(Path::new(dir), tier);
        }
        Some(cmd @ ("train" | "eval" | "dump")) => {
            let mut kv: BTreeMap<String, String> = BTreeMap::new();
            let mut it = args[1..].iter();
            while let (Some(k), Some(v)) = (it.next(), it.next()) {
                kv.insert(k.trim_start_matches("--").to_string(), v.clone());
            }
            let get = |k: &str| kv.get(k).cloned();
            let need = |k: &str| {
                get(k).unwrap_or_else(|| {
                    eprintln!("{usage}");
                    std::process::exit(2)
                })
            };
            let o = Opts {
                tier: Tier::parse(&get("tier").unwrap_or("nano".into()))
                    .expect("tier: nano|mini|base|large|xl"),
                epochs: get("epochs").and_then(|v| v.parse().ok()).unwrap_or(3),
                batch: get("batch").and_then(|v| v.parse().ok()).unwrap_or(32),
                lr: get("lr").and_then(|v| v.parse().ok()).unwrap_or(1e-3),
                seed: get("seed").and_then(|v| v.parse().ok()).unwrap_or(1),
                max_steps: get("max-steps")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(usize::MAX),
                absent_weight: get("absent-weight")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1.0),
                init: get("init").map(|p| {
                    TrainModel::load_f32(Path::new(&p)).unwrap_or_else(|e| panic!("{p}: {e}"))
                }),
                trained: get("trained").map(PathBuf::from),
            };
            let folds: Vec<u8> = get("folds")
                .unwrap_or("0,1,2,3,4".into())
                .split(',')
                .filter_map(|x| x.trim().parse().ok())
                .collect();
            let cases = read_cases(&need("cases"));
            let tok = load_tok(&need("merges"));
            if cmd == "dump" {
                let base = get("base-scores").map(|p| read_base(&p));
                let out = PathBuf::from(need("out"));
                std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
                dump(&cases, base.as_ref(), &tok, o.tier, &folds, &out);
                return;
            }
            let builtin = read_decisions(&need("decisions"));
            if cmd == "eval" {
                let base = read_base(&need("base-scores"));
                let dir = PathBuf::from(need("models"));
                eval_deferring(&cases, &builtin, &base, o.tier, &folds, &dir);
                return;
            }
            let base = get("base-scores").map(|p| read_base(&p));
            let out = PathBuf::from(need("out"));
            std::fs::create_dir_all(&out).unwrap_or_else(|e| panic!("{}: {e}", out.display()));
            let results = out.join(format!(
                "{}_{}_results.jsonl",
                o.tier.name(),
                if base.is_some() { "residual" } else { "plain" }
            ));
            for k in folds {
                let r = run_fold(&cases, &builtin, base.as_ref(), &tok, k, &o, &out);
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&results)
                    .unwrap_or_else(|e| panic!("{}: {e}", results.display()));
                writeln!(f, "{r}").expect("write results");
            }
        }
        _ => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_count_ranks_decisions_and_calibration() {
        let mut m = Metrics::default();
        // Answer 1 ranked second; the decision picks it: correct.
        m.add(&[5.0, 4.0, -9.0], Some(1), Some(1), 0.0);
        // Answer 0 ranked first; abstained.
        m.add(&[3.0, 1.0], None, Some(0), 0.0);
        // No right option; a pick is a wrong edit.
        m.add(&[2.0, 1.0], Some(0), None, 0.0);
        // No right option; abstaining is correct-as-abstention.
        m.add(&[-5.0, -6.0], None, None, 0.0);
        let j = m.json();
        assert_eq!(j["correct_abstained_wrong"], serde_json::json!([1, 2, 1]));
        assert_eq!(j["top1"], 0.5);
        assert_eq!(j["top3"], 1.0);
        assert_eq!(j["mrr"], 0.75);
        assert_eq!(j["precision"], 0.5);
        assert_eq!(j["recall"], 0.5);
        assert_eq!(j["false_repair_rate"], 0.25);
        assert_eq!(j["selective_risk"], 0.5);
        assert_eq!(j["abstention_rate"], 0.5);
        assert_eq!(j["abstained_when_absent"], 0.5);
        let ece = m.ece();
        assert!((0.0..=1.0).contains(&ece));
    }

    #[test]
    fn ece_is_zero_when_confidence_matches_accuracy() {
        let m = Metrics {
            conf: vec![(0.95, true), (0.95, true), (0.05, false), (0.05, false)],
            ..Default::default()
        };
        assert!(m.ece() < 0.051, "{}", m.ece());
    }
}
