//! rosfix-model-f32: runs the f32 training model of a checkpoint on given token ids, so another
//! implementation (the GPU trainer in research/gpu) can check that it computes the same model.
//!
//! Usage: rosfix-model-f32 forward CHECKPOINT.f32 INPUT.txt
//!
//! Each input line is one sequence: token ids separated by spaces, optionally followed by
//! ` | ` and masked-token targets as `position:id` pairs. Each output line is JSON:
//! `{"pooled": [...], "scores": {"head": score, ...}, "mlm": loss}` where `pooled` is the
//! final LayerNorm of the [CLS] position, `scores` every head's score, and `mlm` (only when
//! targets were given) the masked-token loss, the mean cross-entropy over the targets.

use rosfix_model::train::TrainModel;
use rosfix_model::train::pretrain::MlmExample;
use std::fmt::Write as _;
use std::path::Path;

/// One input line: token ids, and the masked positions with their target ids.
type Line = (Vec<u32>, Vec<(usize, u32)>);

fn parse_line(line: &str) -> Result<Line, String> {
    let (ids, targets) = line.split_once('|').unwrap_or((line, ""));
    let ids = ids
        .split_whitespace()
        .map(|s| s.parse::<u32>().map_err(|e| format!("id `{s}`: {e}")))
        .collect::<Result<Vec<_>, _>>()?;
    let targets = targets
        .split_whitespace()
        .map(|s| {
            let (p, t) = s
                .split_once(':')
                .ok_or(format!("target `{s}`: want position:id"))?;
            Ok((
                p.parse().map_err(|e| format!("target `{s}`: {e}"))?,
                t.parse().map_err(|e| format!("target `{s}`: {e}"))?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((ids, targets))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = "usage: rosfix-model-f32 forward CHECKPOINT.f32 INPUT.txt";
    let [cmd, ckpt, input] = args.as_slice() else {
        eprintln!("{usage}");
        std::process::exit(2);
    };
    if cmd != "forward" {
        eprintln!("{usage}");
        std::process::exit(2);
    }
    let m = TrainModel::load_f32(Path::new(ckpt)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    let text = std::fs::read_to_string(input).unwrap_or_else(|e| {
        eprintln!("{input}: {e}");
        std::process::exit(1)
    });
    for (n, line) in text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
    {
        let (ids, targets) = parse_line(line).unwrap_or_else(|e| {
            eprintln!("{input}:{}: {e}", n + 1);
            std::process::exit(1)
        });
        if ids.is_empty() || ids.len() > m.config.ctx as usize {
            eprintln!("{input}:{}: want 1 to {} ids", n + 1, m.config.ctx);
            std::process::exit(1);
        }
        let (pooled, _) = m.forward(&ids);
        let mut out = String::from("{\"pooled\": [");
        for (i, v) in pooled.iter().enumerate() {
            let _ = write!(out, "{}{v}", if i > 0 { ", " } else { "" });
        }
        out.push_str("], \"scores\": {");
        for (i, h) in m.heads.iter().enumerate() {
            let _ = write!(
                out,
                "{}\"{}\": {}",
                if i > 0 { ", " } else { "" },
                h.name,
                m.head_score(i, &pooled)
            );
        }
        out.push('}');
        if !targets.is_empty() {
            let ex = MlmExample {
                ids: ids.clone(),
                positions: targets.iter().map(|t| t.0).collect(),
                targets: targets.iter().map(|t| t.1).collect(),
            };
            let _ = write!(out, ", \"mlm\": {}", m.mlm_eval(&[ex]));
        }
        out.push('}');
        println!("{out}");
    }
}
