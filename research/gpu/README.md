# GPU training for the large and xl tiers

`rosfix_gpu.py` trains rosfix's assist encoders with PyTorch on CUDA. It is built for the
large (about 311 M numbers) and xl (about 1.02 B) tiers, which the Rust trainer cannot train
on a CPU in reasonable time. It works for every tier.

Only gradient descent runs on the GPU. Rust does everything else, on any machine:

| step | where | tool |
|---|---|---|
| tokenize the pretraining text | here | `rosfix-model-pretrain --dump` |
| tokenize the ranking cases, split into folds | here | `rosfix-tier dump` |
| pretrain the encoder | GPU | `rosfix_gpu.py pretrain` |
| train the ranking model per fold | GPU | `rosfix_gpu.py rank` |
| export to int8, calibrate, test against the built-in ranker | here | `rosfix-tier train --trained` |

Both sides read and write the same f32 checkpoint (`rosfix-f32 1`: a header line, then every
tensor in `TrainModel::params` order). So a GPU model goes through exactly the same release
gate as a CPU model.

## 1. Before renting the GPU: prepare the data (this PC)

```sh
B=D:/cargo-target/model/release   # or wherever cargo built the binaries
T=large                           # or xl

# Pretraining windows. repos.txt lists one repository directory per line: the GitHub
# ones, not the rosdistro ones the ranking cases come from, so the encoder never sees a
# test case's files. --code adds Python, C++ and CMake. --tokens caps how much is read.
$B/rosfix-model-pretrain --tier $T --merges research/data/tiers/merges_8192.txt \
  --dump gpu-data/pretrain-$T --code --tokens 2000000000 --repos-list repos.txt

# Ranking cases, tokenized at the tier's context length, with the training split of every
# fold. --base-scores trains residuals on the built-in ranker, as for nano and mini.
$B/rosfix-tier dump --tier $T --cases research/data/tiers/all/cases_all.jsonl \
  --merges research/data/tiers/merges_8192.txt --out gpu-data/rank-$T \
  --base-scores research/data/tiers/all/base_scores_all.jsonl
```

Copy `gpu-data/` and `research/gpu/` to the GPU machine. Training needs nothing else from
this repository.

## 2. On the GPU machine

```sh
pip install -r requirements.txt   # most GPU images already have torch

# Optional, recommended once: check this implementation against the Rust one. Needs the
# rosfix-model-f32 binary (cargo build --release -p rosfix-model).
python rosfix_gpu.py parity --bin ./rosfix-model-f32 --tier nano
python rosfix_gpu.py parity --bin ./rosfix-model-f32 --tier large --seqs 2

# Pretraining (one GPU; for several: torchrun --nproc_per_node 8 rosfix_gpu.py pretrain ...)
python rosfix_gpu.py pretrain --data gpu-data/pretrain-large --out enc-large.f32 --passes 1

# Ranking, every fold, starting from the pretrained encoder
python rosfix_gpu.py rank --data gpu-data/rank-large --init enc-large.f32 --out trained-large
```

Copy `enc-*.f32` and `trained-*/` back. Pretraining writes its checkpoint every
`--save-every` steps, with the optimizer state in `enc-large.state.pt`.
`--resume enc-large.f32` continues an interrupted run. `rank` skips folds whose model
already exists.

## 3. Back here: the release gate

```sh
$B/rosfix-tier train --tier large --cases research/data/tiers/all/cases_all.jsonl \
  --merges research/data/tiers/merges_8192.txt --decisions research/data/tiers/all/decisions_all.jsonl \
  --base-scores research/data/tiers/all/base_scores_all.jsonl \
  --trained trained-large --out models-large
```

This loads each `large_residual_fold<k>.f32` and does no training. It exports the model to
int8 and calibrates its abstention on the next fold. It then tests on the held-out fold
case by case against the built-in ranker, exactly as for a CPU-trained model. Pass the same
cases, base scores and folds that `dump` used.

## Sizes and memory

| tier | numbers | ctx | f32 weights | weights + Adam + gradients |
|---|---|---|---|---|
| large | 311 M | 512 | 1.2 GB | about 5 GB |
| xl | 1.02 B | 512 | 4.1 GB | about 16 GB |

Activations come on top of that. If a GPU runs out of memory, lower `--micro` (sequences per
forward pass) or add `--grad-checkpoint`. Neither changes the result: `--batch` (sequences
per optimizer step) stays the same, through gradient accumulation. xl fits on one 40 GB or
80 GB GPU. For a GPU of 24 GB, use `--micro 4 --grad-checkpoint`.

Pretraining data from the 2,925 corpus repositories is about 64 M tokens of configuration
files, or about 695 M with `--code`. That is roughly 2 tokens per number for large and 0.7
for xl. Twenty or more is the usual target, so `--passes` above 1 repeats the text: helpful
to a point, then it overfits. Watch the held-out loss in `enc-*.log.jsonl`. More repositories
are the real fix.

## What matches the Rust trainer, and what does not

These match `train.rs` and `train/pretrain.rs`:
- the architecture
- the weight layout and initialisation
- Adam (0.9, 0.999, 1e-8, no weight decay) with the gradient norm clipped to 1
- the learning-rate schedules (linear warm-up, linear decay to a tenth)
- the 80/10/10 masking that never hides [CLS]
- the per-sequence mean loss
- the listwise loss with a fixed "none of these" score of 0
- the absent-answer weight
- the residual start with a zero head

These differ:
- **Random numbers.** The data order, masks and initial weights come from other generators.
- **Floating-point order.** Sums run in another order, and in bf16 under autocast. So a seed
  does not reproduce a CPU run bit for bit. The int8 export, calibration and test are
  deterministic Rust, as before.
- **Learning rates.** The defaults are lower for base, large and xl (`PRETRAIN_LR`,
  `RANK_LR` in the script). These are starting points, not tuned values. The Rust trainer
  uses 1e-3 for every tier.
- **Batch size.** Pretraining uses 256 windows per step here, against 32 in Rust.
