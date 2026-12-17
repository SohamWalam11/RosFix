# Training the built-in fix ranker

`rosfix --assist` must sometimes **pick one option** for a finding that has no deterministic
fix (e.g. `max_lin_vel` → which declared parameter?). It does so with a learned ranker
(`crates/ros2-safety-lint/src/assist/learned.rs`):

- 16 string features per (wrong text, option) pair: edit and transposition distance,
  character 2-/3-gram overlap, word overlap after ROS abbreviation expansion, prefix/suffix
  match, abbreviation (subsequence and word-prefix) coverage, length and word-count ratios,
  and the option's position and margin in the lexical ranking;
- a 16→16→1 MLP scores each option; a softmax over the options **plus a fixed
  "none of these" score** decides, so the ranker can abstain when no option is meant;
- 321 parameters (~1 KB), compiled into the binary from `learned_weights.rs`.

Training and evaluation are plain Rust, with no Python and no GPU. They run in about 15 s on a laptop.

## Train

```bash
cargo run --release -p ros2-safety-mutate --bin rosfix-train
# options: --data extra.jsonl (repeatable) --epochs 40 --seed 7 --per-name 3 --force
#          --absent-weight W --seeds N --calib-ratio R[,R...] --per-rule-calib --compare old.rs
```

This regenerates `crates/ros2-safety-lint/src/assist/learned_weights.rs`; rebuild rosfix to ship it.

## Data

| Source | How | Notes |
|---|---|---|
| Synthetic (always) | built in | The real parameter names and executables of upstream nodes in the embedded knowledge packs (Nav2, ros2_controllers, ros2_control, slam_toolbox, robot_localization, …), corrupted the way people get them wrong: typos, double typos, abbreviations, abbreviation+typo, dropped or swapped words, camelCase, plurals. Options are the other names of the same node, top 8 by lexical rank, as at runtime. |
| "Answer absent" (always) | built in | The same corruptions with the intended name removed from the options, plus unrelated names. Every pick is wrong here; this teaches the ranker to abstain. |
| Mutation benchmark | `rosfix-bench <workspaces> --emit-dataset synthetic.jsonl` | Mutations at real sites in real workspaces. |
| Real fix commits | `python mine_fixes.py --repos repos.txt --out mined.jsonl` (needs only `git` and `rosfix` on PATH; no API token: the license is read from each clone's LICENSE file) | Only Apache-2.0 / MIT / BSD repositories, with provenance stored for each example. |

JSONL lines are `{"current": "...", "options": [...], "answer": <index>, "repo": "...", "op": "..."}`.

## Evaluation and the shipping gate

Cases are assigned to **5 folds by package (or repository)**. A run tests on one fold,
calibrates on the next and trains on the other three. A held-out case is **dropped if its name
also occurs in training**: packages share many names (e.g. Nav2 base-class parameters), so a
split by package alone would test mostly on names the ranker has already seen. Fold 0 is the
shipped model.

1. Train listwise (cross-entropy over options + "none") with Adam. `--absent-weight W` weighs
   "answer absent" cases W times; `--seeds N` trains N networks and averages their scores.
2. Calibrate on the calibration fold: lower all scores (raise the relative
   attractiveness of "none") until the learned ranker makes no more wrong edits than the
   lexical ranker. `--calib-ratio R` asks for at most R times the lexical ranker's wrong
   edits, a margin for unseen packages; `--max-shift S` raises the limit of the lowering
   (default 4.0). A comma list of ratios evaluates each on the same networks and ships the one
   that passes the gate with the most correct picks; `--per-rule-calib` gives each rule with at
   least 200 calibration cases its own shift.
3. Report fold 0's held-out results per corruption type, and all 5 folds (mean ± sd), against
   the lexical ranker with the runtime's abstention rule.
4. **Write the weights only if**, summed over all folds, the learned ranker is right more often
   than the lexical one **and** makes no more wrong edits (counting picks on "answer absent"
   cases as wrong). `--force` overrides.

Current model (8 Dec 2026): trained with the real-context cases of
`research/data/tiers/real_cases.jsonl` (10,874 names in 135 of 1,052 repositories, misspelled with the
same corruptions and offered the options rosfix gives at that place; written by
`rosfix-bench --tier-cases`; 23 MB, not in the repository yet) besides the synthetic ones, with
"answer absent" cases weighted 4 times in the loss:

    rosfix-train --data research/data/tiers/real_cases.jsonl --absent-weight 4 --max-shift 10

Pooled over 5 folds (9,547 name-disjoint held-out cases; lexical ranker 4,171 correct, 54 wrong
edits), best setting that passes the gate per run (`--calib-ratio 0.4,0.5,0.6,0.7,0.8,1.0
--sweep-per-rule`):

| hidden | absent weight | seeds | calibration | correct | wrong edits |
|---:|---:|---:|---|---:|---:|
| 16 | 1 | 1 | ratio 0.6 (4 Dec model) | 5,429 | 52 |
| 16 | 1 | 3 | ratio 0.6, per rule | 6,182 | 53 |
| 16 | 2 | 1 | ratio 0.4 | 5,754 | 53 |
| 16 | 2 | 3 | ratio 0.4, per rule | 6,028 | 50 |
| **16** | **4** | **1** | **ratio 1.0 (shipped)** | **6,438** | **50** |
| 16 | 4 | 3 | ratio 0.7, per rule | 6,332 | 54 |
| 32 | 1 | 1 | ratio 0.8, per rule | 6,188 | 48 |
| 32 | 2 | 1 | ratio 0.8, per rule | 6,191 | 43 |
| 32 | 2 | 3 | ratio 0.8, per rule | 6,694 | 53 |
| 32 | 4 | 1 | ratio 0.7 | 6,057 | 53 |

The shipped setting passes with the plain calibration rule (ratio 1.0), keeps the model at
one 16-unit network (1.3 KB) and needs no per-rule shifts. Ensembles (`--seeds`) and per-rule
shifts (`--per-rule-calib`) did not help consistently: per-rule shifts fit the calibration fold
and often made more wrong edits on the test fold. The 32-unit network with 3 seeds was right most
often but at 53 wrong edits, just inside the gate, with 6 times the weights. Ratio 0.6 with
absent weight 4 is the cautious alternative: 6,194 correct, 41 wrong edits.

Fold 0 (shipped) is correct on 1,471 of 2,161 answer-offered cases (lexical 1,118) with 4 wrong
edits in 2,840 (lexical 14). Fold 1 still makes more wrong edits than lexical ranking (1.79% vs
1.08%). On the same fold-0 cases the synthetic-only model of 24 Nov (which never trained on fold
0) is right 1,647 times with 7 wrong edits (`--compare old_learned_weights.rs`): it picks more
often and is wrong more often.

Previous model (24 Nov 2026, synthetic cases only,
[`paper/data/rosfix_train_2026-11-24.txt`](../paper/data/rosfix_train_2026-11-24.txt)): fold 0
correct on 738 of 1,062 answer-offered cases (lexical 575) with 7 wrong edits in 1,791 cases
(lexical 30); pooled 48 wrong edits vs. 59.

Wrong picks are the number to drive down: abstaining is always safe, because the finding is still
reported. Every pick is also verified by re-analysis, and assisted fixes are written only
with `--fix --write --accept-assist`.

Limitations: the synthetic corruptions are designed by us, so held-out accuracy measures
how well the ranker handles *these kinds* of mistakes, not a recall estimate for real-world
bugs. The real-context cases put those corruptions into real files and option sets, but the
mistakes are still generated; mined real fixes (`--data mined.jsonl`) close that gap.
