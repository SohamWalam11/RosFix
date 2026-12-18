# Assist models (--model)

    rosfix fix --assist [--model builtin|nano|mini|base|large|xl|FILE.rfm]

`--assist` picks one value from each finding's closed set of valid answers (see
`rosfix docs assist`). `--model` chooses what scores those values:

    builtin   the default: a 321-number network compiled into rosfix, reading 16 string
              features of the wrong text and each candidate (microseconds per finding)
    nano      downloadable tiers: one int8 transformer encoder in three sizes. They also
    mini      read the rule that fired and the source lines around the mistake, not only
    base      the two names
    FILE.rfm  any model file in rosfix's format, given by path

Every model only scores rosfix's candidates against a fixed "none of these" score. It never
writes text. A candidate is picked only if its probability is at least 0.5 and at least 0.2
above the runner-up. Every pick is verified by re-analysis, and assisted fixes are written
only with `--accept-assist`.

## Status

No tier has been released. A tier is released only if, in every fold of rosfix's
name-disjoint cross-validation, it is correct more often than the built-in ranker and makes
no more wrong edits. The first trained nano does not pass:

    trained alone           fold 0: 9 correct, 25 wrong edits (built-in: 738 and 7)
    on top of the built-in  all folds: 1,302 correct vs 1,298; 48 wrong edits vs 48

The training cases are synthetic, and their source context adds little beyond the names.
Tiers need training data with real context first. Until a tier is released, the built-in
ranker is what `--assist` uses.

## Tiers

All tiers run on the CPU with no GPU, network or Python. Nano, mini and base use one
thread. Large and xl split each large matrix's rows, and the attention heads, over up to 8
threads (`ROSFIX_MODEL_THREADS` sets the limit; 1 turns it off). Every tier gives
bit-identical scores on every machine, whatever the number of threads.

    tier  layers/width/heads  context  numbers  file     per candidate (64 tokens)
    nano  2 / 128 / 2         128      1.46 M   1.6 MB   5 ms
    mini  4 / 256 / 4         256      5.32 M   5.5 MB   25 ms
    base  6 / 512 / 8         384      23.3 M   23.6 MB  85 ms
    large 24 / 1024 / 16      512      311 M    313 MB   0.75 s
    xl    20 / 2048 / 16      512      1.02 B   1.03 GB  1.9-2.1 s

Large and xl are sized for training on a GPU and have not been trained. On the CPU they
are too slow for interactive use. Their timings were measured while the laptop was busy and
short of memory; on one thread they took 1.1 s (large) and 4.2-5.2 s (xl).

Timings are medians on a 15 W laptop under normal load. A finding has up to eight
candidates, so a finding costs up to eight times this. `rosfix-model-bench` measures your
machine.

## Installing a tier

    rosfix model list          sizes, release status and what is installed
    rosfix model pull nano     download a released tier and install it

`model pull` only downloads tiers in the release list compiled into rosfix, from the rosfix
model repository on Hugging Face or the rosfix GitHub releases. The download runs in the same
sandboxed helper process as `--online`. Redirects are followed one by one, and each must stay
on HTTPS and on those sites' download hosts. The file must have the released size and SHA-256,
load as a model of the right tier and have a ranking head. Otherwise it is deleted. A good file
replaces `<cache>/models/<tier>.rfm` in one step. `--show-queries` prints the URL first. While
no tier is released, `model pull` explains that and downloads nothing.

## Loading rules

- `--model nano` (or `mini`, `base`) loads `<cache>/models/<tier>.rfm`. The cache is
  `ROSFIX_CACHE_DIR`, else `$XDG_CACHE_HOME/rosfix`, `%LOCALAPPDATA%\rosfix` or
  `~/.cache/rosfix`. The file must have the SHA-256 of a released model, which is compiled
  into rosfix. A swapped or damaged file is refused.
- `--model FILE.rfm` loads any model file. That is your choice, so the hash is not checked
  against the release list, but it is shown in the model name (`nano@08b4deed`).
- Every `.rfm` file ends with a SHA-256 of its contents, and every tensor shape is checked on
  load. Files over 256 MiB are refused.
- A model trained as a correction on top of the built-in ranker says so in its metadata
  (`"residual_on": "builtin"`). Its scores are then added to the built-in scores, as in
  training, and its name shows `+builtin`.
- Any failure prints the reason and falls back to the built-in ranker, so `--assist` keeps
  working.

## Building and training models

The runtime and trainer are the `rosfix-model` crate, in plain Rust. Everything below is
reproducible byte for byte from a seed.

    rosfix-model-bench [--tier nano|mini|base|large|xl] [--dir DIR]
        size, load time and latency per query on this machine; with --dir the
        model files are kept and reused, so a second run measures loading and
        scoring alone (for peak memory)

    rosfix-model-bpe --merges 7935 --out merges.txt --repos-in DIR
        learn the 8,192-token tokenizer from the ROS 2 config files of the
        repositories in DIR; reports bytes per token on held-out repositories

    rosfix-train [--data real_cases.jsonl]
        train the built-in ranker on real repair sites only (default file:
        research/data/tiers/real_cases.jsonl, from research/tier_cases.py or
        the Hugging Face dataset); writes the weights only if, over 5
        repository folds, it beats the lexical ranker

    rosfix-train --dump-tier cases.jsonl
        the built-in ranker's training cases, with rule, source context and the
        exact input text of every candidate

    rosfix-train --out /tmp/w.rs --force --decisions held_out.jsonl --base-scores scores.jsonl
        each fold's built-in picks and scores, for the paired comparison and for
        training on top of the built-in ranker

    rosfix-tier stats cases.jsonl merges.txt
        input lengths, truncation per tier, answer leaks in the context

    rosfix-tier train --cases cases.jsonl --merges merges.txt --decisions held_out.jsonl
                      --out DIR [--tier nano] [--base-scores scores.jsonl] [--epochs N]
        train fold by fold; calibrate on the next fold, test on the held-out fold,
        compare case by case with the built-in ranker; writes DIR/<tier>_*_fold<k>.rfm

    rosfix-tier eval ... --models DIR [--tier nano] [--folds 0,1,2,3,4]
        score the trained fold models again; writes DIR/<tier>_deferring_scores_fold<k>.jsonl

    rosfix-tier report --models DIR [--tier nano]
        benchmark report from those scores, per fold and in total, for the built-in
        ranker and the tier: top-1, top-3, MRR, precision, recall, false repair rate,
        selective risk, coverage, abstention rate, ECE, and the release gate

`rosfix-train` and `rosfix-tier` are in the repository's `ros2-safety-mutate` crate and are not
installed with rosfix.
