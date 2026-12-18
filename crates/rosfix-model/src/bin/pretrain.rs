//! rosfix-model-pretrain: masked-token pretraining of a tier encoder on ROS 2 repositories.
//!
//! Every directory given is one repository. Files are the ones rosfix reads (YAML, launch,
//! URDF/xacro/SRDF, package.xml) and, with `--code`, CMakeLists.txt, Python and C++ sources,
//! at most 256 KiB each, in sorted path order. Each file is tokenized whole and cut into
//! windows of the tier's context length. One repository in ten (by name hash) is held out:
//! its windows give the held-out loss printed during training.
//!
//! Training runs until `--tokens` window tokens have been seen (repeating the windows in a
//! new shuffled order when they run out), with a linear warm-up and a linear decay of the
//! learning rate to a tenth. The f32 encoder is written to `--out` every `--save-every` steps
//! and at the end; `rosfix-tier train --init` starts a ranking model from it.
//!
//! The repositories used here should not be the ones the ranking cases come from: the
//! encoder would otherwise have seen the test cases' files, intact.
//!
//! Usage: rosfix-model-pretrain --tier nano|mini|base|large|xl --merges merges.txt --out enc.f32
//!          [--tokens N] [--batch 32] [--lr 1e-3] [--mask 0.15] [--seed 1] [--code]
//!          [--save-every 500] [--resume enc.f32] REPO_DIR... | --repos-list FILE
//!
//! With `--dump DIR` (instead of `--out`) it trains nothing: it writes the token windows it
//! would train on, for the GPU trainer in research/gpu: `train.u16` / `held.u16` (every
//! window's ids as little-endian u16, one after another), `train.idx` / `held.idx` (the
//! windows' start offsets plus the end, little-endian u64) and `meta.json`. `--tokens` still
//! caps how much text is read.

use rosfix_model::train::pretrain::{MlmExample, mask};
use rosfix_model::train::{Adam, Rng, TrainModel};
use rosfix_model::{Tier, Tokenizer};
use std::path::{Path, PathBuf};
use std::time::Instant;

const MAX_FILE: u64 = 256 * 1024;

fn wanted(p: &Path, code: bool) -> bool {
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let config = [
        ".yaml",
        ".yml",
        ".launch.py",
        ".launch.xml",
        ".launch",
        ".urdf",
        ".xacro",
        ".srdf",
        ".sdf",
    ]
    .iter()
    .any(|e| name.ends_with(e))
        || name == "package.xml";
    let source = name == "cmakelists.txt"
        || [".py", ".cpp", ".cc", ".cxx", ".hpp", ".hh", ".h"]
            .iter()
            .any(|e| name.ends_with(e));
    config || (code && source)
}

fn walk(dir: &Path, code: bool, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if e.file_name() != ".git" {
                walk(&p, code, out);
            }
        } else if ft.is_file()
            && wanted(&p, code)
            && e.metadata().map(|m| m.len() <= MAX_FILE).unwrap_or(false)
        {
            out.push(p);
        }
    }
}

fn fnv1a(s: &[u8]) -> u64 {
    s.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Token windows of one file: [CLS] + up to ctx - 1 tokens each; the last, shorter window is
/// kept if it has at least 16 tokens.
fn windows(tok: &Tokenizer, text: &str, ctx: usize, out: &mut Vec<Vec<u32>>) -> usize {
    let ids = tok.encode(text, usize::MAX);
    let body = &ids[1..];
    let mut n = 0;
    for w in body.chunks(ctx - 1) {
        if w.len() >= 16 {
            let mut v = Vec::with_capacity(w.len() + 1);
            v.push(ids[0]);
            v.extend_from_slice(w);
            n += v.len();
            out.push(v);
        }
    }
    n
}

/// Writes `windows` as `NAME.u16` and `NAME.idx` (see the module docs).
fn dump_windows(dir: &Path, name: &str, windows: &[Vec<u32>]) {
    let mut ids = Vec::new();
    let mut idx = Vec::with_capacity((windows.len() + 1) * 8);
    let mut at = 0u64;
    for w in windows {
        idx.extend_from_slice(&at.to_le_bytes());
        for &t in w {
            let t = u16::try_from(t).expect("token id above u16: vocabulary too large to dump");
            ids.extend_from_slice(&t.to_le_bytes());
        }
        at += w.len() as u64;
    }
    idx.extend_from_slice(&at.to_le_bytes());
    for (ext, bytes) in [("u16", ids), ("idx", idx)] {
        let p = dir.join(format!("{name}.{ext}"));
        std::fs::write(&p, bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    }
}

fn shuffle<T>(v: &mut [T], rng: &mut Rng) {
    for i in (1..v.len()).rev() {
        v.swap(i, rng.below(i + 1));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut tier = None;
    let (mut merges, mut out, mut resume, mut list) = (None, None, None, None);
    let mut dump: Option<PathBuf> = None;
    let (mut tokens, mut batch, mut lr, mut rate, mut seed) =
        (30_000_000u64, 32usize, 1e-3f32, 0.15f32, 1u64);
    let (mut code, mut save_every) = (false, 500usize);
    let mut repos: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    let usage = "usage: rosfix-model-pretrain --tier nano|mini|base|large|xl --merges merges.txt --out enc.f32 [--tokens N] [--batch 32] [--lr 1e-3] [--mask 0.15] [--seed 1] [--code] [--save-every 500] [--resume enc.f32] REPO_DIR... | --repos-list FILE\n       rosfix-model-pretrain --tier T --merges merges.txt --dump DIR [--tokens N] [--seed 1] [--code] REPO_DIR... | --repos-list FILE";
    while i < args.len() {
        let flag = args[i].clone();
        let mut val = || {
            i += 1;
            args.get(i).cloned().unwrap_or_else(|| {
                eprintln!("{usage}");
                std::process::exit(2)
            })
        };
        match flag.as_str() {
            "--tier" => tier = Tier::parse(&val()),
            "--merges" => merges = Some(val()),
            "--out" => out = Some(PathBuf::from(val())),
            "--dump" => dump = Some(PathBuf::from(val())),
            "--resume" => resume = Some(PathBuf::from(val())),
            "--repos-list" => list = Some(val()),
            "--tokens" => tokens = val().parse().expect("--tokens"),
            "--batch" => batch = val().parse().expect("--batch"),
            "--lr" => lr = val().parse().expect("--lr"),
            "--mask" => rate = val().parse().expect("--mask"),
            "--seed" => seed = val().parse().expect("--seed"),
            "--save-every" => save_every = val().parse().expect("--save-every"),
            "--code" => code = true,
            "-h" | "--help" => {
                println!("{usage}");
                return;
            }
            other => repos.push(PathBuf::from(other)),
        }
        i += 1;
    }
    let (Some(tier), Some(merges)) = (tier, merges) else {
        eprintln!("{usage}");
        std::process::exit(2);
    };
    if out.is_none() == dump.is_none() {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    if let Some(l) = list {
        let text = std::fs::read_to_string(&l).unwrap_or_else(|e| panic!("{l}: {e}"));
        repos.extend(
            text.lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from),
        );
    }
    // Seeded random order, and reading stops once the training text reaches the token budget
    // (one pass over that much text), so a large corpus is neither biased by name nor held
    // in memory whole.
    repos.sort();
    repos.dedup();
    shuffle(&mut repos, &mut Rng(seed ^ 0x5eed));
    let tok = Tokenizer::from_text(
        &std::fs::read_to_string(&merges).unwrap_or_else(|e| panic!("{merges}: {e}")),
    )
    .unwrap_or_else(|e| panic!("{merges}: {e}"));
    let config = tier.config();
    let ctx = config.ctx as usize;

    let t0 = Instant::now();
    let (mut train, mut held) = (Vec::new(), Vec::new());
    let (mut n_train, mut n_held, mut n_files) = (0usize, 0usize, 0usize);
    let mut n_repos = 0;
    for r in &repos {
        if n_train as u64 >= tokens {
            break;
        }
        n_repos += 1;
        let mut files = Vec::new();
        walk(r, code, &mut files);
        let name = r.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let is_held = fnv1a(name.as_bytes()).is_multiple_of(10);
        for f in files {
            let Ok(bytes) = std::fs::read(&f) else {
                continue;
            };
            let text = String::from_utf8_lossy(&bytes);
            if text.contains('\0') {
                continue; // binary, or would collide with MASK
            }
            n_files += 1;
            if is_held {
                n_held += windows(&tok, &text, ctx, &mut held);
            } else {
                n_train += windows(&tok, &text, ctx, &mut train);
            }
        }
    }
    eprintln!(
        "{n_repos} of {} repositories read, {n_files} files: {} training windows ({n_train} tokens), {} held-out ({n_held} tokens), in {:.0} s",
        repos.len(),
        train.len(),
        held.len(),
        t0.elapsed().as_secs_f64()
    );
    if train.is_empty() {
        eprintln!("no training text");
        std::process::exit(1);
    }
    if let Some(dir) = dump {
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        dump_windows(&dir, "train", &train);
        dump_windows(&dir, "held", &held);
        let merges_text = std::fs::read_to_string(&merges).unwrap_or_default();
        let meta = format!(
            "{{\"format\": 1, \"tier\": \"{}\", \"vocab\": {}, \"d\": {}, \"layers\": {}, \"heads\": {}, \"ffn\": {}, \"ctx\": {}, \"mask_id\": {}, \"cls_id\": {}, \"code\": {code}, \"seed\": {seed}, \"repos_read\": {n_repos}, \"files\": {n_files}, \"train_windows\": {}, \"train_tokens\": {n_train}, \"held_windows\": {}, \"held_tokens\": {n_held}, \"merges_fnv1a\": \"{:016x}\"}}\n",
            tier.name(),
            config.vocab,
            config.d,
            config.layers,
            config.heads,
            config.ffn,
            config.ctx,
            rosfix_model::train::pretrain::MASK,
            rosfix_model::tokenizer::CLS,
            train.len(),
            held.len(),
            fnv1a(merges_text.as_bytes()),
        );
        std::fs::write(dir.join("meta.json"), meta).expect("write meta.json");
        eprintln!("windows written to {}", dir.display());
        return;
    }
    let out = out.expect("checked above");
    let mut rng = Rng(seed);
    shuffle(&mut held, &mut rng);
    held.truncate(256);
    let held: Vec<MlmExample> = held
        .iter()
        .map(|w| {
            mask(
                w,
                rate,
                config.vocab,
                &mut Rng(fnv1a(&w.len().to_le_bytes()) ^ seed),
            )
        })
        .collect();

    let mut m = match &resume {
        Some(p) => TrainModel::load_f32(p).unwrap_or_else(|e| panic!("{e}")),
        None => TrainModel::init(tier.name(), config, &[], seed),
    };
    let tokens_per_step = (n_train / train.len()) * batch;
    let steps = (tokens / tokens_per_step as u64).max(1) as usize;
    let warmup = (steps / 50).clamp(1, 500);
    eprintln!(
        "{}: {} numbers, {steps} steps of {batch} windows (~{tokens} tokens, {:.1} passes over the text), held-out loss before: {:.4}",
        tier.name(),
        config.params(),
        tokens as f64 / n_train as f64,
        m.mlm_eval(&held)
    );
    let mut order: Vec<usize> = (0..train.len()).collect();
    shuffle(&mut order, &mut rng);
    let mut cursor = 0;
    let t = Instant::now();
    let mut avg = 0.0f32;
    for step in 1..=steps {
        let scale = if step <= warmup {
            step as f32 / warmup as f32
        } else {
            1.0 - 0.9 * (step - warmup) as f32 / (steps - warmup).max(1) as f32
        };
        let opt = Adam {
            lr: lr * scale,
            ..Adam::default()
        };
        let mut b = Vec::with_capacity(batch);
        for _ in 0..batch {
            if cursor == order.len() {
                shuffle(&mut order, &mut rng);
                cursor = 0;
            }
            b.push(mask(&train[order[cursor]], rate, config.vocab, &mut rng));
            cursor += 1;
        }
        let loss = m.pretrain_step(&b, &opt) / batch as f32;
        avg = if step == 1 {
            loss
        } else {
            0.98 * avg + 0.02 * loss
        };
        if step % 50 == 0 || step == steps {
            let secs = t.elapsed().as_secs_f64();
            eprintln!(
                "step {step}/{steps}: loss {avg:.4}, lr {:.2e}, {:.2} s/step, {:.0} s, eta {:.0} min",
                opt.lr,
                secs / step as f64,
                secs,
                secs / step as f64 * (steps - step) as f64 / 60.0
            );
        }
        if step % save_every == 0 || step == steps {
            eprintln!("step {step}: held-out loss {:.4}", m.mlm_eval(&held));
            m.save_f32(&out)
                .unwrap_or_else(|e| panic!("{}: {e}", out.display()));
        }
    }
    eprintln!("written {}", out.display());
}
