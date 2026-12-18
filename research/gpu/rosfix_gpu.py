#!/usr/bin/env python3
"""GPU trainer for rosfix's assist tiers, built for large and xl (works for every tier).

It trains the model of crates/rosfix-model (train.rs, train/pretrain.rs) with PyTorch on
CUDA, and reads and writes the same f32 checkpoints (`rosfix-f32 1`). Everything around the
training stays in Rust: the token ids come from Rust dumps, and `rosfix-tier train --trained
DIR` exports each fold model to int8, calibrates it and tests it against the built-in ranker,
exactly as for a model trained on the CPU.

Commands
  parity    checks this implementation against the Rust one (needs rosfix-model-f32)
  pretrain  masked-token pretraining on the windows `rosfix-model-pretrain --dump` wrote
  rank      listwise ranking training per fold on the cases `rosfix-tier dump` wrote

Several GPUs: torchrun --nproc_per_node N rosfix_gpu.py pretrain|rank ...

What matches the Rust trainer: the architecture (pre-LayerNorm, GELU tanh, learned positions,
[CLS] pooling, linear heads), the weight layout and initialisation (N(0, 0.02), zero biases,
unit gains), Adam (0.9, 0.999, 1e-8, no weight decay) with the global gradient norm clipped to
1, the learning-rate schedules, the 80/10/10 masking that never hides [CLS], the mean loss per
sequence, and the listwise loss with a fixed "none of these" score of 0. What differs: the
random numbers, and floating-point sums run in another order (and in bf16 under autocast), so
a seed does not give the same bits as on the CPU.
"""

import argparse
import json
import math
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
import torch
import torch.distributed as dist
import torch.nn as nn
import torch.nn.functional as F
from torch.utils.checkpoint import checkpoint

CLS = 256  # tokenizer.rs
MASK = 0  # train/pretrain.rs: byte 0, which never occurs in text

# lib.rs Tier::config: (d, layers, heads, ffn, ctx); the vocabulary is 8,192 for every tier.
TIERS = {
    "nano": (128, 2, 2, 512, 128),
    "mini": (256, 4, 4, 1024, 256),
    "base": (512, 6, 8, 2048, 384),
    "large": (1024, 24, 16, 4096, 512),
    "xl": (2048, 20, 16, 8192, 512),
}
VOCAB = 8192

# Starting learning rates. The Rust trainer uses 1e-3 for every tier, which suits nano and
# mini; larger encoders are usually unstable at that rate, so they start lower here.
PRETRAIN_LR = {"nano": 1e-3, "mini": 1e-3, "base": 5e-4, "large": 3e-4, "xl": 2e-4}
RANK_LR = {"nano": 1e-3, "mini": 1e-3, "base": 3e-4, "large": 1e-4, "xl": 5e-5}


# ---------------------------------------------------------------------------------------------
# Model


class Config:
    def __init__(self, vocab, d, layers, heads, ffn, ctx):
        self.vocab, self.d, self.layers, self.heads, self.ffn, self.ctx = vocab, d, layers, heads, ffn, ctx
        if d % heads:
            raise ValueError(f"d ({d}) must be a multiple of heads ({heads})")

    @staticmethod
    def of_tier(tier):
        d, layers, heads, ffn, ctx = TIERS[tier]
        return Config(VOCAB, d, layers, heads, ffn, ctx)

    def as_tuple(self):
        return (self.vocab, self.d, self.layers, self.heads, self.ffn, self.ctx)

    def params(self):
        """net.rs Config::params: stored numbers without heads."""
        v, d, f, c = self.vocab, self.d, self.ffn, self.ctx
        layer = 2 * d + (3 * d * d + 3 * d) + (d * d + d) + 2 * d + (d * f + f) + (f * d + d)
        return v * d + c * d + self.layers * layer + 2 * d


class Layer(nn.Module):
    def __init__(self, c):
        super().__init__()
        self.heads = c.heads
        self.ln1 = nn.LayerNorm(c.d, eps=1e-5)
        self.qkv = nn.Linear(c.d, 3 * c.d)  # rows: Q, then K, then V; head h is slice h*hd..
        self.out = nn.Linear(c.d, c.d)
        self.ln2 = nn.LayerNorm(c.d, eps=1e-5)
        self.ff1 = nn.Linear(c.d, c.ffn)
        self.ff2 = nn.Linear(c.ffn, c.d)

    def forward(self, h, keys):
        b, t, d = h.shape
        hd = d // self.heads
        q, k, v = self.qkv(self.ln1(h)).split(d, dim=-1)
        q, k, v = (x.view(b, t, self.heads, hd).transpose(1, 2) for x in (q, k, v))
        # Padding keys are hidden; every real position attends to every real position, as in
        # net.rs (no causal mask). Scale 1/sqrt(hd) is SDPA's default.
        a = F.scaled_dot_product_attention(q, k, v, attn_mask=keys)
        x = h + self.out(a.transpose(1, 2).reshape(b, t, d))
        return x + self.ff2(F.gelu(self.ff1(self.ln2(x)), approximate="tanh"))


class Encoder(nn.Module):
    def __init__(self, c, tier, head_names=()):
        super().__init__()
        self.c, self.tier, self.head_names = c, tier, list(head_names)
        self.emb = nn.Parameter(torch.empty(c.vocab, c.d))
        self.pos = nn.Parameter(torch.empty(c.ctx, c.d))
        self.layers = nn.ModuleList(Layer(c) for _ in range(c.layers))
        self.lnf = nn.LayerNorm(c.d, eps=1e-5)
        self.head_w = nn.Parameter(torch.empty(len(self.head_names), c.d))
        self.head_b = nn.Parameter(torch.zeros(len(self.head_names)))
        self.grad_checkpoint = False
        self.reset(0)

    @torch.no_grad()
    def reset(self, seed):
        """train.rs TrainModel::init: N(0, 0.02) matrices and embeddings, zero biases, unit
        LayerNorm gains."""
        g = torch.Generator().manual_seed(seed)
        for name, p in self.named_parameters():
            if name.endswith("weight") and p.dim() == 1 or name.endswith("bias") or name == "head_b":
                p.fill_(1.0 if name.endswith("weight") else 0.0)
            else:
                p.copy_(torch.randn(p.shape, generator=g) * 0.02)

    def ordered(self):
        """Every tensor in train.rs TrainModel::params order, with its shape there."""
        out = [self.emb, self.pos]
        for l in self.layers:
            out += [l.ln1.weight, l.ln1.bias, l.qkv.weight, l.qkv.bias, l.out.weight, l.out.bias,
                    l.ln2.weight, l.ln2.bias, l.ff1.weight, l.ff1.bias, l.ff2.weight, l.ff2.bias]
        out += [self.lnf.weight, self.lnf.bias]
        for i in range(len(self.head_names)):
            out += [self.head_w[i], self.head_b[i : i + 1]]
        return out

    def hidden(self, ids, lengths):
        """Every position's final hidden state, before the final LayerNorm."""
        t = ids.shape[1]
        h = F.embedding(ids, self.emb) + self.pos[:t]
        keys = (torch.arange(t, device=ids.device)[None, :] < lengths[:, None])[:, None, None, :]
        for l in self.layers:
            if self.grad_checkpoint and self.training:
                h = checkpoint(l, h, keys, use_reentrant=False)
            else:
                h = l(h, keys)
        return h

    def pooled(self, ids, lengths):
        return self.lnf(self.hidden(ids, lengths)[:, 0])

    def scores(self, ids, lengths, head):
        return self.pooled(ids, lengths) @ self.head_w[head] + self.head_b[head]

    @torch.no_grad()
    def copy_encoder_from(self, other):
        """train/pretrain.rs copy_encoder_from: embeddings, layers and final LayerNorm."""
        if self.c.as_tuple() != other.c.as_tuple():
            raise ValueError(f"pretrained encoder has shape {other.c.as_tuple()}, this tier {self.c.as_tuple()}")
        mine, theirs = self.ordered(), other.ordered()
        n = len(theirs) - 2 * len(other.head_names)
        for a, b in zip(mine[:n], theirs[:n]):
            a.copy_(b)


def save_f32(model, path):
    """train/pretrain.rs save_f32: a text header line, then every tensor as little-endian f32."""
    c = model.c
    header = (f"rosfix-f32 1 tier={model.tier} vocab={c.vocab} d={c.d} layers={c.layers} heads={c.heads} "
              f"ffn={c.ffn} ctx={c.ctx} out_heads={','.join(model.head_names)}\n")
    path = Path(path)
    tmp = path.with_name(path.name + ".tmp")
    with open(tmp, "wb") as f:
        f.write(header.encode())
        for p in model.ordered():
            f.write(p.detach().float().cpu().contiguous().numpy().astype("<f4").tobytes())
    os.replace(tmp, path)


def load_f32(path):
    """train/pretrain.rs load_f32."""
    data = Path(path).read_bytes()
    nl = data.index(b"\n")
    fields = data[:nl].decode().split(" ")
    if fields[:2] != ["rosfix-f32", "1"]:
        raise ValueError(f"{path}: not a rosfix f32 checkpoint")
    kv = dict(f.split("=", 1) for f in fields[2:] if "=" in f)
    c = Config(*(int(kv[k]) for k in ("vocab", "d", "layers", "heads", "ffn", "ctx")))
    heads = [h for h in kv.get("out_heads", "").split(",") if h]
    m = Encoder(c, kv.get("tier", ""), heads)
    flat = np.frombuffer(data, dtype="<f4", offset=nl + 1)
    at = 0
    with torch.no_grad():
        for p in m.ordered():
            n = p.numel()
            if at + n > flat.size:
                raise ValueError(f"{path}: checkpoint is truncated")
            p.copy_(torch.from_numpy(flat[at : at + n].copy()).view(p.shape))
            at += n
    if at != flat.size:
        raise ValueError(f"{path}: checkpoint has trailing data")
    return m


# ---------------------------------------------------------------------------------------------
# Training machinery shared by both commands


class Run:
    """Device, precision and (with torchrun) the process group."""

    def __init__(self, args):
        self.world = int(os.environ.get("WORLD_SIZE", "1"))
        self.rank = int(os.environ.get("RANK", "0"))
        local = int(os.environ.get("LOCAL_RANK", "0"))
        if self.world > 1:
            dist.init_process_group("nccl")
        if torch.cuda.is_available():
            torch.cuda.set_device(local)
            self.device = torch.device("cuda", local)
            torch.backends.cuda.matmul.allow_tf32 = True
            torch.backends.cudnn.allow_tf32 = True
        else:
            self.device = torch.device("cpu")
            if self.rank == 0:
                print("warning: no CUDA device; training on the CPU (only useful for a smoke test)", file=sys.stderr)
        p = args.precision
        if p == "auto":
            p = "bf16" if self.device.type == "cuda" and torch.cuda.is_bf16_supported() else "fp32"
        self.dtype = torch.bfloat16 if p == "bf16" else None

    def autocast(self):
        if self.dtype is None:
            return torch.autocast(self.device.type, enabled=False)
        return torch.autocast(self.device.type, dtype=self.dtype)

    def wrap(self, model):
        model.to(self.device)
        if self.world > 1:
            return nn.parallel.DistributedDataParallel(model, device_ids=[self.device.index])
        return model

    def log(self, *a):
        if self.rank == 0:
            print(*a, file=sys.stderr, flush=True)

    def done(self):
        if self.world > 1:
            dist.barrier()
            dist.destroy_process_group()


def adam(model, lr):
    # train.rs Adam::default(): no weight decay; torch's update is the same formula.
    return torch.optim.Adam(model.parameters(), lr=lr, betas=(0.9, 0.999), eps=1e-8, weight_decay=0.0)


def step_with(model, opt, lr):
    for g in opt.param_groups:
        g["lr"] = lr
    torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)  # Adam::default().clip
    opt.step()
    opt.zero_grad(set_to_none=True)


def pad(seqs, device):
    lengths = torch.tensor([len(s) for s in seqs], dtype=torch.long)
    ids = torch.zeros(len(seqs), int(lengths.max()), dtype=torch.long)
    for i, s in enumerate(seqs):
        ids[i, : len(s)] = torch.as_tensor(np.asarray(s, dtype=np.int64))
    return ids.to(device, non_blocking=True), lengths.to(device, non_blocking=True)


def accumulate(model, parts, run):
    """Runs `parts` (callables returning a loss), backward after each; with several GPUs the
    gradients are exchanged only after the last one."""
    total = 0.0
    for i, part in enumerate(parts):
        ctx = model.no_sync() if (run.world > 1 and i < len(parts) - 1) else _null()
        with ctx:
            loss = part()
            loss.backward()
        total += float(loss.detach())
    return total


class _null:
    def __enter__(self):
        return self

    def __exit__(self, *a):
        return False


# ---------------------------------------------------------------------------------------------
# pretrain


class Windows:
    """Token windows written by `rosfix-model-pretrain --dump` (NAME.u16 + NAME.idx)."""

    def __init__(self, folder, name):
        path = Path(folder) / f"{name}.u16"
        # np.memmap refuses an empty file (no held-out repository among those read).
        self.ids = np.memmap(path, dtype="<u2", mode="r") if path.stat().st_size else np.zeros(0, "<u2")
        self.idx = np.fromfile(Path(folder) / f"{name}.idx", dtype="<u8")

    def __len__(self):
        return len(self.idx) - 1

    def __getitem__(self, i):
        return np.asarray(self.ids[self.idx[i] : self.idx[i + 1]], dtype=np.int64)

    def tokens(self):
        return int(self.idx[-1])


def mask_batch(ids, lengths, rate, vocab, gen):
    """train/pretrain.rs mask(): about `rate` of the tokens after [CLS] are picked (at least one
    per sequence); 80% become MASK, 10% a random real token (never MASK or CLS), 10% stay."""
    b, t = ids.shape
    pos = torch.arange(t, device=ids.device)[None, :]
    valid = (pos >= 1) & (pos < lengths[:, None])
    pick = (torch.rand(b, t, generator=gen, device=ids.device) < rate) & valid
    lonely = ~pick.any(1) & (lengths > 1)
    if lonely.any():
        r = 1 + (torch.rand(b, generator=gen, device=ids.device) * (lengths - 1).float()).long().clamp(max=t - 2)
        rows = lonely.nonzero(as_tuple=True)[0]
        pick[rows, r[rows]] = True
    u = torch.rand(b, t, generator=gen, device=ids.device)
    rnd = 1 + (torch.rand(b, t, generator=gen, device=ids.device) * (vocab - 2)).long()
    rnd = rnd + (rnd >= CLS).long()
    inp = ids.clone()
    inp[pick & (u < 0.8)] = MASK
    swap = pick & (u >= 0.8) & (u < 0.9)
    inp[swap] = rnd[swap]
    return inp, pick


class MlmLoss(nn.Module):
    """Masked-token loss of a batch: for each sequence the mean cross-entropy over its picked
    positions (train/pretrain.rs mlm_loss_into), summed over the batch. The logits are the
    final LayerNorm against every token embedding (tied: no extra parameters)."""

    def __init__(self, enc):
        super().__init__()
        self.enc = enc

    def forward(self, inp, targets, lengths, pick):
        h = self.enc.hidden(inp, lengths)
        rows, cols = pick.nonzero(as_tuple=True)
        logits = (self.enc.lnf(h[rows, cols]) @ self.enc.emb.t()).float()
        ce = F.cross_entropy(logits, targets[rows, cols], reduction="none")
        return (ce / pick.sum(1).clamp(min=1).float()[rows]).sum()


def cmd_pretrain(args):
    run = Run(args)
    meta = json.loads((Path(args.data) / "meta.json").read_text())
    tier = args.tier or meta["tier"]
    c = Config.of_tier(tier)
    if (meta["vocab"], meta["ctx"]) != (c.vocab, c.ctx):
        sys.exit(f"the windows were cut for {meta['tier']} (ctx {meta['ctx']}); dump again with --tier {tier}")
    train, held = Windows(args.data, "train"), Windows(args.data, "held")
    enc = load_f32(args.resume) if args.resume else Encoder(c, tier)
    if not args.resume:
        enc.reset(args.seed)
    enc.grad_checkpoint = args.grad_checkpoint
    model = run.wrap(MlmLoss(enc))
    lr0 = args.lr or PRETRAIN_LR[tier]
    opt = adam(model, lr0)

    micro = args.micro
    per_step = micro * run.world
    if args.batch % per_step:
        sys.exit(f"--batch {args.batch} must be a multiple of --micro {micro} x {run.world} GPUs")
    accum = args.batch // per_step
    mean_len = train.tokens() / max(len(train), 1)
    budget = args.tokens or int(train.tokens() * args.passes)
    steps = max(1, int(budget / (mean_len * args.batch)))
    warmup = min(max(steps // 50, 1), 500)  # bin/pretrain.rs

    state_path = Path(args.out).with_suffix(".state.pt")
    start = 1
    rng = np.random.default_rng(args.seed)
    order = rng.permutation(len(train))
    cursor = 0
    if args.resume and state_path.exists():
        st = torch.load(state_path, map_location="cpu", weights_only=False)
        opt.load_state_dict(st["opt"])
        start, cursor, order = st["step"] + 1, st["cursor"], st["order"]
        rng = np.random.default_rng()
        rng.bit_generator.state = st["rng"]
        run.log(f"resumed at step {start}")
    gen = torch.Generator(device=run.device).manual_seed(args.seed * 1000 + run.rank + start)

    # Fixed held-out batch: the first 256 windows of a seeded shuffle, masked once.
    hsel = np.random.default_rng(args.seed).permutation(len(held))[:256]
    hids, hlen = pad([held[i] for i in hsel], run.device) if len(hsel) else (None, None)
    if hids is not None:
        hinp, hpick = mask_batch(hids, hlen, args.mask, c.vocab, torch.Generator(device=run.device).manual_seed(args.seed))

    def held_loss():
        if hids is None:
            return float("nan")
        model.eval()
        with torch.no_grad(), run.autocast():
            total = 0.0
            for s in range(0, len(hsel), micro):
                sl = slice(s, s + micro)
                total += float(model(hinp[sl], hids[sl], hlen[sl], hpick[sl]))
        model.train()
        return total / len(hsel)

    run.log(f"{tier}: {c.params():,} numbers, {len(train):,} windows ({train.tokens():,} tokens), {steps:,} steps "
            f"of {args.batch} windows (~{budget:,} tokens, {budget / max(train.tokens(), 1):.2f} passes, "
            f"{budget / c.params():.1f} tokens per number), {run.world} GPU(s), accumulation {accum}")
    if start == 1:
        run.log(f"held-out loss before: {held_loss():.4f}")
    log = open(Path(args.out).with_suffix(".log.jsonl"), "a") if run.rank == 0 else None
    t0, avg = time.time(), None
    model.train()
    for step in range(start, steps + 1):
        scale = step / warmup if step <= warmup else 1.0 - 0.9 * (step - warmup) / max(steps - warmup, 1)
        picks = []
        for _ in range(args.batch):
            if cursor == len(order):
                order, cursor = rng.permutation(len(train)), 0
            picks.append(order[cursor])
            cursor += 1
        mine = picks[run.rank :: run.world]

        def part(chunk):
            def f():
                ids, lengths = pad([train[i] for i in chunk], run.device)
                inp, pick = mask_batch(ids, lengths, args.mask, c.vocab, gen)
                with run.autocast():
                    total = model(inp, ids, lengths, pick)
                # DDP averages over GPUs: scale so the result is the mean over the whole batch.
                return total * run.world / args.batch
            return f

        loss = accumulate(model, [part(mine[i : i + micro]) for i in range(0, len(mine), micro)], run)
        step_with(model, opt, lr0 * scale)
        loss_all = loss / run.world
        if run.world > 1:
            t = torch.tensor([loss_all], device=run.device)
            dist.all_reduce(t)
            loss_all = float(t)
        avg = loss_all if avg is None else 0.98 * avg + 0.02 * loss_all
        if step % args.log_every == 0 or step == steps:
            secs = time.time() - t0
            done = step - start + 1
            run.log(f"step {step}/{steps}: loss {avg:.4f}, lr {lr0 * scale:.2e}, {secs / done:.2f} s/step, "
                    f"{done * args.batch * mean_len / secs:,.0f} tokens/s, eta {secs / done * (steps - step) / 60:.0f} min")
        if step % args.save_every == 0 or step == steps:
            hl = held_loss()
            if run.rank == 0:
                save_f32(enc, args.out)
                torch.save({"opt": opt.state_dict(), "step": step, "cursor": cursor, "order": order,
                            "rng": rng.bit_generator.state}, state_path)
                log.write(json.dumps({"step": step, "loss": avg, "held_loss": hl, "seconds": time.time() - t0}) + "\n")
                log.flush()
            held = "no held-out windows" if math.isnan(hl) else f"held-out loss {hl:.4f}"
            run.log(f"step {step}: {held}, written {args.out}")
    run.done()


# ---------------------------------------------------------------------------------------------
# rank


def cmd_rank(args):
    run = Run(args)
    data = Path(args.data)
    meta = json.loads((data / "meta.json").read_text())
    tier = meta["tier"]
    c = Config(*(meta["config"][k] for k in ("vocab", "d", "layers", "heads", "ffn", "ctx")))
    if c.as_tuple() != Config.of_tier(tier).as_tuple():
        sys.exit(f"{data}: shape differs from tier {tier} in this script")
    head_name = meta["head"]
    residual = meta["residual"]
    kind = "residual" if residual else "plain"
    cases = {}
    with open(data / "cases.jsonl") as f:
        for line in f:
            v = json.loads(line)
            cases[v["idx"]] = (v["answer"], [np.asarray(x, dtype=np.int64) for x in v["inputs"]])
    init = load_f32(args.init) if args.init else None
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    folds = [int(x) for x in args.folds.split(",")] if args.folds else meta["folds"]
    lr0 = args.lr or RANK_LR[tier]
    for k in folds:
        path = out / f"{tier}_{kind}_fold{k}.f32"
        if path.exists() and not args.overwrite:
            run.log(f"fold {k}: {path} exists, skipped (--overwrite to train again)")
            continue
        fold = json.loads((data / f"fold{k}.json").read_text())
        train = fold["train"]
        base = {int(i): s for i, s in fold["base"].items()}

        enc = Encoder(c, tier, [head_name])
        enc.reset(args.seed ^ k)
        if init is not None:
            enc.copy_encoder_from(init)
        if residual:
            with torch.no_grad():
                enc.head_w.zero_()  # start exactly at the built-in ranker (rosfix_tier.rs)
        enc.grad_checkpoint = args.grad_checkpoint
        model = run.wrap(Scorer(enc))
        opt = adam(model, lr0)

        steps_per_epoch = math.ceil(len(train) / args.batch)
        total = min(steps_per_epoch * args.epochs, args.max_steps or 1 << 62)
        warmup = max(total // 20, 1)
        run.log(f"fold {k}: {len(train):,} training cases, {total:,} steps of {args.batch}, lr {lr0:g}"
                f"{', residual on the built-in ranker' if residual else ''}{', from ' + args.init if args.init else ''}")
        rng = np.random.default_rng(args.seed * 31 + k)
        t0, step, epochs = time.time(), 0, []
        model.train()
        for epoch in range(args.epochs):
            order = rng.permutation(len(train))
            run_sum, run_n = 0.0, 0
            for s in range(0, len(order), args.batch):
                if step >= total:
                    break
                lr = lr0 * (step + 1) / warmup if step < warmup else lr0 * (1 - 0.9 * (step - warmup) / max(total - warmup, 1))
                batch = [train[i] for i in order[s : s + args.batch]]
                mine = batch[run.rank :: run.world]

                def part(chunk, denom=len(batch)):
                    return lambda: rank_loss(model, chunk, cases, base, args.absent_weight, run, denom)

                parts = [part(mine[i : i + args.micro]) for i in range(0, len(mine), args.micro)]
                if not parts:
                    # Fewer cases than GPUs in the last batch: this GPU still takes part in the
                    # gradient exchange, with a zero contribution.
                    parts = [lambda: model(*pad([np.array([CLS])], run.device)).sum() * 0.0]
                loss = accumulate(model, parts, run)
                step_with(model, opt, lr)
                run_sum += loss * len(batch) / run.world  # this GPU's summed case losses
                run_n += len(mine)
                step += 1
                if step % args.log_every == 0 or step == total:
                    secs = time.time() - t0
                    run.log(f"  fold {k} epoch {epoch} step {step}/{total}: loss {run_sum / max(run_n, 1):.4f}, "
                            f"{secs / step:.2f} s/step, {secs:.0f} s")
            epochs.append({"epoch": epoch, "loss": run_sum / max(run_n, 1)})
            if step >= total:
                break
        if run.rank == 0:
            save_f32(enc, path)
            side = {"tier": tier, "fold": k, "kind": kind, "steps": step, "batch": args.batch, "lr": lr0,
                    "absent_weight": args.absent_weight, "seed": args.seed, "train_cases": len(train),
                    "train_seconds": time.time() - t0, "epochs": epochs, "init": args.init or "",
                    "gpus": run.world, "precision": "bf16" if run.dtype else "fp32",
                    "torch": torch.__version__}
            path.with_suffix(".json").write_text(json.dumps(side, indent=1) + "\n")
            run.log(f"fold {k}: written {path} in {time.time() - t0:.0f} s")
        if run.world > 1:
            dist.barrier()
    run.done()


class Scorer(nn.Module):
    def __init__(self, enc):
        super().__init__()
        self.enc = enc

    def forward(self, ids, lengths):
        return self.enc.scores(ids, lengths, 0)


def rank_loss(model, chunk, cases, base, absent_weight, run, denom):
    """train.rs rank_loss_into for each case: softmax over the candidates' scores (plus the
    built-in ranker's when residual) and a fixed "none of these" score of 0; the target is the
    answer or "none"; cases without an answer weigh `absent_weight`. Returns the weighted sum /
    the whole batch's size (times the GPU count, which DDP's averaging divides out)."""
    seqs, owner, slot, answers, weights, extra = [], [], [], [], [], []
    for j, idx in enumerate(chunk):
        answer, inputs = cases[idx]
        b = base.get(idx, [])
        for n, x in enumerate(inputs):
            seqs.append(x)
            owner.append(j)
            slot.append(n)
            extra.append(b[n] if n < len(b) else 0.0)
        answers.append(answer)
        weights.append(1.0 if answer is not None else absent_weight)
    width = max((len(cases[i][1]) for i in chunk), default=0)
    dev = run.device
    table = torch.full((len(chunk), width + 1), float("-inf"), device=dev)
    table[:, width] = 0.0  # "none of these"
    if seqs:
        ids, lengths = pad(seqs, dev)
        with run.autocast():
            s = model(ids, lengths)
        s = s.float() + torch.tensor(extra, device=dev)
        table = table.index_put((torch.tensor(owner, device=dev), torch.tensor(slot, device=dev)), s)
    target = torch.tensor([width if a is None else a for a in answers], device=dev)
    ce = F.cross_entropy(table, target, reduction="none")
    return (ce * torch.tensor(weights, device=dev)).sum() * run.world / denom


# ---------------------------------------------------------------------------------------------
# parity


def cmd_parity(args):
    """Random model, random sequences: this file's pooled vectors, head scores and masked-token
    losses against `rosfix-model-f32 forward` on the same checkpoint, plus a save/load round
    trip. Runs in fp32 without TF32, sequences of different lengths in one padded batch."""
    torch.backends.cuda.matmul.allow_tf32 = False
    torch.backends.cudnn.allow_tf32 = False
    dev = torch.device(args.device if args.device else ("cuda" if torch.cuda.is_available() else "cpu"))
    c = Config.of_tier(args.tier)
    if args.shape:
        d, layers, heads, ffn, ctx = (int(x) for x in args.shape.split(","))
        c = Config(VOCAB, d, layers, heads, ffn, ctx)
    m = Encoder(c, args.tier, ["rank", "other"])
    m.reset(args.seed)
    g = torch.Generator().manual_seed(args.seed + 1)
    with torch.no_grad():  # non-trivial gains and biases, so their layout is tested too
        for name, p in m.named_parameters():
            if p.dim() == 1:
                p.add_(torch.randn(p.shape, generator=g) * 0.1)
    rng = np.random.default_rng(args.seed)
    seqs, targets = [], []
    for i in range(args.seqs):
        n = int(rng.integers(2, c.ctx + 1)) if i else c.ctx
        s = np.concatenate([[CLS], rng.integers(1, c.vocab, n - 1)])
        s[s == CLS] = 1
        pos = sorted(set(int(x) for x in rng.integers(1, n, max(1, n // 7))))
        tgt = {p: int(s[p]) for p in pos}
        for p in pos:
            s[p] = MASK
        seqs.append(s)
        targets.append(tgt)
    with tempfile.TemporaryDirectory() as tmp:
        ck, inp = Path(tmp) / "m.f32", Path(tmp) / "in.txt"
        save_f32(m, ck)
        back = load_f32(ck)
        same = all(torch.equal(a, b) for a, b in zip(m.ordered(), back.ordered()))
        inp.write_text("".join(" ".join(map(str, s)) + " | " + " ".join(f"{p}:{t}" for p, t in tgt.items()) + "\n"
                               for s, tgt in zip(seqs, targets)))
        r = subprocess.run([args.bin, "forward", str(ck), str(inp)], capture_output=True, text=True)
        if r.returncode:
            sys.exit(f"{args.bin} failed:\n{r.stderr}")
        rust = [json.loads(l) for l in r.stdout.splitlines() if l.strip()]
    m.to(dev).eval()
    with torch.no_grad():
        ids, lengths = pad(seqs, dev)
        h = m.hidden(ids, lengths)
        pooled = m.lnf(h[:, 0])
        worst_pooled = worst_score = worst_mlm = 0.0
        for i, (rs, tgt) in enumerate(zip(rust, targets)):
            pv = pooled[i].double().cpu().numpy()
            worst_pooled = max(worst_pooled, float(np.abs(pv - np.asarray(rs["pooled"])).max()))
            for hi, name in enumerate(m.head_names):
                mine = float(pooled[i] @ m.head_w[hi] + m.head_b[hi])
                worst_score = max(worst_score, abs(mine - rs["scores"][name]))
            pos = torch.tensor(list(tgt), device=dev)
            logits = m.lnf(h[i, pos]) @ m.emb.t()
            mine = float(F.cross_entropy(logits, torch.tensor(list(tgt.values()), device=dev)))
            worst_mlm = max(worst_mlm, abs(mine - rs["mlm"]))
    tol = args.tol
    ok = same and worst_pooled < tol and worst_score < tol and worst_mlm < tol
    print(json.dumps({"shape": c.as_tuple(), "sequences": len(seqs), "device": str(dev), "round_trip": same,
                      "max_diff_pooled": worst_pooled, "max_diff_score": worst_score, "max_diff_mlm": worst_mlm,
                      "tolerance": tol, "ok": ok}, indent=1))
    sys.exit(0 if ok else 1)


# ---------------------------------------------------------------------------------------------


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("parity", help="check this implementation against rosfix-model-f32")
    p.add_argument("--bin", required=True, help="path to rosfix-model-f32")
    p.add_argument("--tier", default="nano", choices=TIERS)
    p.add_argument("--shape", help="d,layers,heads,ffn,ctx instead of the tier's (keeps the CPU side small)")
    p.add_argument("--seqs", type=int, default=6)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--tol", type=float, default=2e-3)
    p.add_argument("--device")

    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--data", required=True, help="directory the Rust dump wrote")
    common.add_argument("--seed", type=int, default=1)
    common.add_argument("--lr", type=float, help="peak learning rate (default per tier, see PRETRAIN_LR / RANK_LR)")
    common.add_argument("--precision", default="auto", choices=["auto", "bf16", "fp32"])
    common.add_argument("--grad-checkpoint", action="store_true", help="recompute layers in the backward pass (less memory)")
    common.add_argument("--log-every", type=int, default=50)

    p = sub.add_parser("pretrain", parents=[common], help="masked-token pretraining")
    p.add_argument("--out", required=True, help="encoder checkpoint (.f32); .state.pt and .log.jsonl go next to it")
    p.add_argument("--tier", choices=TIERS, help="default: the tier the windows were cut for")
    p.add_argument("--tokens", type=int, help="token budget (default: --passes over the training windows)")
    p.add_argument("--passes", type=float, default=1.0)
    p.add_argument("--batch", type=int, default=256, help="windows per optimizer step, over all GPUs")
    p.add_argument("--micro", type=int, default=32, help="windows per forward pass on one GPU")
    p.add_argument("--mask", type=float, default=0.15)
    p.add_argument("--save-every", type=int, default=1000)
    p.add_argument("--resume", help="continue from this checkpoint (and its .state.pt)")

    p = sub.add_parser("rank", parents=[common], help="listwise ranking training per fold")
    p.add_argument("--out", required=True, help="directory for <tier>_<kind>_fold<k>.f32 (+ .json)")
    p.add_argument("--folds", help="default: the folds that were dumped")
    p.add_argument("--init", help="pretrained encoder (.f32) every fold starts from")
    p.add_argument("--epochs", type=int, default=3)
    p.add_argument("--batch", type=int, default=32, help="cases per optimizer step, over all GPUs")
    p.add_argument("--micro", type=int, default=8, help="cases per forward pass on one GPU")
    p.add_argument("--max-steps", type=int)
    p.add_argument("--absent-weight", type=float, default=1.0)
    p.add_argument("--overwrite", action="store_true")

    args = ap.parse_args()
    {"parity": cmd_parity, "pretrain": cmd_pretrain, "rank": cmd_rank}[args.cmd](args)


if __name__ == "__main__":
    main()
