---
license: apache-2.0
language:
  - en
library_name: rosfix
pipeline_tag: text-ranking
tags:
  - ros2
  - robotics
  - static-analysis
  - rust
  - configuration
  - program-repair
datasets:
  - SohamW11/rosfix-knowledge-packs
model-index:
  - name: rosfix-assist
    results:
      - task:
          type: text-ranking
          name: Repair-value ranking with abstention
        dataset:
          type: SohamW11/rosfix-knowledge-packs
          name: rosfix synthetic and real-context corruptions, held-out packages and names, fold 0 (answer offered, n=2161)
          split: test
        metrics:
          - type: accuracy
            name: Correct picks (learned)
            value: 68.07
          - type: accuracy
            name: Correct picks (lexical baseline)
            value: 51.74
          - type: error_rate
            name: Wrong picks (learned)
            value: 0.05
      - task:
          type: text-ranking
          name: Abstention when the answer is absent
        dataset:
          type: SohamW11/rosfix-knowledge-packs
          name: rosfix synthetic and real-context corruptions, held-out packages and names, fold 0 (answer absent, n=679)
          split: test
        metrics:
          - type: accuracy
            name: Correct abstentions (learned)
            value: 99.56
          - type: accuracy
            name: Correct abstentions (lexical baseline)
            value: 98.09
      - task:
          type: text-ranking
          name: 5-fold cross-validation (pooled)
        dataset:
          type: SohamW11/rosfix-knowledge-packs
          name: rosfix synthetic and real-context corruptions, 5 package folds, name-disjoint (n=9547)
          split: test
        metrics:
          - type: accuracy
            name: Correct (learned)
            value: 67.43
          - type: accuracy
            name: Correct (lexical baseline)
            value: 43.69
          - type: error_rate
            name: Wrong edits (learned)
            value: 0.52
          - type: error_rate
            name: Wrong edits (lexical baseline)
            value: 0.57---

# rosfix-assist: fix ranker for ROS 2 configuration errors

The built-in fix assistant of [rosfix](https://github.com/SohamWalam11/ros2-safety-lint), a
static checker for silent ROS 2 misconfigurations. Licensed under Apache-2.0 or MIT, at your
option.

When rosfix finds a value with no mechanical fix (for example `max_lin_vel` for a node that
declares `max_linear_velocity`), the finding carries the closed set of valid names: declared
parameters, joints, frames, executables, controllers. This model ranks that set and either
picks one option or **abstains**. It never generates text. Every pick is verified by
re-analysing the workspace, and is written only with `rosfix fix --write --accept-assist`.

## Model

| | |
|---|---|
| Architecture | 16 hand-built string features → MLP 16→16→1 (tanh), softmax over the options plus a fixed "none of these" score |
| Parameters | 289 weights + 32 normalisation constants (≈1.3 KB as f32) |
| Runtime | Pure Rust, compiled into the rosfix binary; no ML runtime, no GPU, no network |
| Files | `learned_weights.rs` (the weights), `learned.rs` (features and inference) |

`learned.rs` is an **excerpt** of the rosfix source, included so you can read exactly how the
features are computed and the weights applied. It does not compile on its own: it uses
`super::lexical` (the ROS abbreviation table and lexical ranker) and
`crate::util::edit_distance`. The full, buildable module is in the rosfix repository:
[`src/assist/`](https://github.com/SohamWalam11/ros2-safety-lint/tree/main/crates/ros2-safety-lint/src/assist)
([`learned.rs`](https://github.com/SohamWalam11/ros2-safety-lint/blob/main/crates/ros2-safety-lint/src/assist/learned.rs),
[`lexical.rs`](https://github.com/SohamWalam11/ros2-safety-lint/blob/main/crates/ros2-safety-lint/src/assist/lexical.rs),
[`util.rs`](https://github.com/SohamWalam11/ros2-safety-lint/blob/main/crates/ros2-safety-lint/src/util.rs)).

Features (per option): edit and transposition distance, character 2- and 3-gram overlap, word
overlap after ROS abbreviation expansion (`vel`→`velocity`, `freq`→`frequency`, …),
prefix/suffix match, abbreviation (subsequence and word-prefix) coverage, length and word-count
ratios, and the option's rank and margin under lexical similarity.

## Training data

- **Synthetic, from real names:** the parameter names and executables that upstream ROS 2
  packages actually declare, taken from rosfix's
  [knowledge packs](https://huggingface.co/datasets/SohamW11/rosfix-knowledge-packs) (Nav2,
  ros2_controllers, ros2_control, slam_toolbox, robot_localization, …; Humble, Jazzy and Kilted
  branches). They're corrupted the way people get them wrong: typos, double typos,
  abbreviations, abbreviation+typo, dropped or swapped words, camelCase, plurals (16,456 cases).
- **Real context:** 10,874 names in the launch and parameter files of 1,462 public ROS 2
  repositories, corrupted the same way and offered the options rosfix gives at that place
  (P003: 7,572, L001: 3,302). The mistakes are generated, not collected from users.
- **"Answer absent" cases:** the same corruptions with the intended name removed from the
  options, plus unrelated names. Every pick there is wrong, and they teach the model to abstain.
- **Split by package and name:** cases are assigned to 5 folds by package (real-context cases
  by repository); a run tests on one fold, calibrates on the next and trains on the rest. A
  held-out case is dropped if its name also occurs in training. The shipped model is fold 0:
  12,823 training, 2,021 calibration and 2,840 held-out cases (6,331 more held-out cases
  shared a name with training and were excluded).

Trained in plain Rust (`rosfix-train`, 40 epochs of Adam on a laptop CPU, deterministic for a
given seed). "Answer absent" cases weigh 4 times in the loss (`--absent-weight 4`), so a wrong
pick costs more than a missed one. Calibration then lowers all scores until the model makes no
more wrong edits than the lexical ranker on the calibration fold. The weights are written only
if, summed over all 5 folds, the model is right more often than the lexical ranker *and* makes no
more wrong edits.
## Results (held-out packages and names)

Retrained on 8 December 2026. Shipped model (fold 0), correct / abstained / wrong:

| | n | lexical ranker | **this model** |
|---|---:|---|---|
| answer offered | 2,161 | 1,118 / 1,042 / 1 | **1,471** / 689 / **1** |
| answer absent | 679 | — / 666 / 13 | — / **676** / **3** |
| **all** | 2,840 | 1,118 / 1,708 / 14 | **1,471** / 1,365 / **4** |

It is stronger on typos, double typos, abbreviations and plurals, and weaker on camelCase and
dropped words, where it abstains instead.

5-fold cross-validation (share of all held-out cases):

| fold | n | lexical correct | learned correct | lexical wrong | learned wrong |
|---|---:|---:|---:|---:|---:|
| 0 | 2,840 | 39.4% | **51.8%** | 0.49% | **0.14%** |
| 1 | 1,394 | 31.0% | **51.4%** | **1.08%** | 1.79% |
| 2 | 1,167 | 46.3% | **71.3%** | 0.60% | **0.51%** |
| 3 | 2,520 | 57.6% | **86.6%** | **0.16%** | 0.36% |
| 4 | 1,626 | 38.7% | **76.0%** | 0.86% | **0.37%** |
| pooled | 9,547 | 43.7% | **67.4%** | 0.57% | **0.52%** |

Pooled, the model is right 6,438 times against 4,171 and makes 50 wrong edits against 54 (the
4 December model: 5,429 and 52). Fold 1 still makes more wrong edits than lexical ranking.
Abstaining is always safe, because the finding is still reported, and every pick is verified by
re-analysis.

The previous model (synthetic cases only) fixed all 28 misspelled executable names of the
rosfix mutation benchmark (lexical: 12); the benchmark has not been re-run with this model.
## Limitations

The corruptions are generated, also in the real-context cases. The accuracy above measures
these *kinds* of mistakes, not recall on bugs in the wild. The model ranks only the options rosfix offers, so it can't fix a
value when the intended name isn't among them (it abstains instead).

## Use

```bash
cargo install rosfix         # Rust 1.88+; PyPI wheels follow with v0.2.3
rosfix fix --assist          # preview assisted fixes
```

Reproduce the weights in the source repository:
`cargo run --release -p ros2-safety-mutate --bin rosfix-train -- --data real_cases.jsonl --absent-weight 4 --max-shift 10`.
The real-context cases (`real_cases.jsonl`, 23 MB) are not published yet.

## Citation

```bibtex
@misc{walam2026rosfix,
  title  = {Cross-Language Static Analysis for {ROS} 2: Detecting Shadow Configuration Drift},
  author = {Walam, Soham Kishor},
  year   = {2026},
  note   = {rosfix, \url{https://github.com/SohamWalam11/ros2-safety-lint}}
}
```
