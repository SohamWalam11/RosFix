//! Masked-token pretraining for the tier encoders, and f32 checkpoints.
//!
//! The ranking cases are few (thousands to a hundred thousand) for encoders of 1.5 to 23
//! million numbers. Pretraining first teaches the encoder what ROS 2 files look like, from
//! unlabelled text: a share of the tokens of each sequence is hidden and the model predicts
//! them (BERT's objective). The prediction layer is the token embedding itself (tied), so
//! pretraining adds no parameters and nothing extra is exported: a ranking head is then
//! trained on top of the pretrained encoder.
//!
//! The tokenizer has no spare id, so [`MASK`] is byte 0 (NUL), which never occurs in the
//! text files rosfix reads.
//!
//! Like ranking training, a step runs on [`SHARDS`] threads whose gradients are added in a
//! fixed order, so a seed gives the same model on every machine.

use super::{
    Adam, Grads, LayerCache, Param, Rng, SHARDS, TrainModel, axpy, dot, ln_backward, ln_forward,
    slot_lnf, softmax,
};
use crate::net::Config;
use crate::tokenizer::CLS;

/// The id that replaces a hidden token: byte 0 (NUL), absent from text.
pub const MASK: u32 = 0;

/// One pretraining sequence: the token ids the model sees (some replaced), the positions it
/// must predict and the original ids there.
#[derive(Debug, Clone)]
pub struct MlmExample {
    pub ids: Vec<u32>,
    pub positions: Vec<usize>,
    pub targets: Vec<u32>,
}

/// Hides about `rate` of the tokens of `ids` (never [`CLS`] at position 0, at least one when
/// there is any): 80% become [`MASK`], 10% a random token, 10% stay as they are.
pub fn mask(ids: &[u32], rate: f32, vocab: u32, rng: &mut Rng) -> MlmExample {
    let mut out = ids.to_vec();
    let (mut positions, mut targets) = (Vec::new(), Vec::new());
    for (p, id) in ids.iter().enumerate().skip(1) {
        if rng.unit() < rate {
            positions.push(p);
            targets.push(*id);
        }
    }
    if positions.is_empty() && ids.len() > 1 {
        let p = 1 + rng.below(ids.len() - 1);
        positions.push(p);
        targets.push(ids[p]);
    }
    for &p in &positions {
        let r = rng.unit();
        out[p] = if r < 0.8 {
            MASK
        } else if r < 0.9 {
            // a random real token: bytes 1..=255 or a merge, never MASK or CLS
            let k = 1 + rng.below(vocab as usize - 2) as u32;
            if k >= CLS { k + 1 } else { k }
        } else {
            out[p]
        };
    }
    MlmExample {
        ids: out,
        positions,
        targets,
    }
}

impl TrainModel {
    /// Every position's final hidden state (before the final LayerNorm), with the layer
    /// caches for the backward pass.
    fn forward_tokens(&self, ids: &[u32]) -> (Vec<Vec<f32>>, Vec<LayerCache>) {
        let d = self.config.d as usize;
        let ids = &ids[..ids.len().min(self.config.ctx as usize)];
        let mut h: Vec<Vec<f32>> = ids
            .iter()
            .enumerate()
            .map(|(p, id)| {
                let t = (*id).min(self.config.vocab - 1) as usize;
                let e = &self.emb.w[t * d..(t + 1) * d];
                let q = &self.pos.w[p * d..(p + 1) * d];
                e.iter().zip(q).map(|(a, b)| a + b).collect()
            })
            .collect();
        let mut caches = Vec::with_capacity(self.layers.len());
        for l in &self.layers {
            let (out, c) = self.layer_forward(l, h);
            caches.push(c);
            h = out;
        }
        (h, caches)
    }

    /// Masked-token loss of one sequence (mean cross-entropy over its hidden positions):
    /// final LayerNorm, then logits against every token embedding. Adds the gradients to `g`
    /// and returns the loss.
    pub fn mlm_loss_into(&self, ex: &MlmExample, g: &mut Grads) -> f32 {
        let c = self.config;
        let (d, vocab) = (c.d as usize, c.vocab as usize);
        let n_ctx = ex.ids.len().min(c.ctx as usize);
        let picks: Vec<(usize, u32)> = ex
            .positions
            .iter()
            .zip(&ex.targets)
            .filter(|(p, _)| **p < n_ctx)
            .map(|(p, t)| (*p, *t))
            .collect();
        if picks.is_empty() {
            return 0.0;
        }
        let (h, caches) = self.forward_tokens(&ex.ids);
        let scale = 1.0 / picks.len() as f32;
        let nl = self.layers.len();
        let mut dh = vec![vec![0.0f32; d]; h.len()];
        let mut loss = 0.0f32;
        let mut logits = vec![0.0f32; vocab];
        for (p, target) in picks {
            let (y, xhat, rstd) = ln_forward(&h[p], &self.lnf_g.w, &self.lnf_b.w);
            for (v, l) in logits.iter_mut().enumerate() {
                *l = dot(&self.emb.w[v * d..(v + 1) * d], &y);
            }
            softmax(&mut logits);
            let t = (target as usize).min(vocab - 1);
            loss -= scale * logits[t].max(1e-12).ln();
            logits[t] -= 1.0;
            // logits now holds dloss/dlogit (before `scale`).
            let mut dy = vec![0.0f32; d];
            let demb = &mut g.slots[0];
            for (v, dl) in logits.iter().enumerate() {
                let s = scale * dl;
                if s == 0.0 {
                    continue;
                }
                let row = v * d..(v + 1) * d;
                axpy(&mut dy, s, &self.emb.w[row.clone()]);
                axpy(&mut demb[row], s, &y);
            }
            let (dg, db) = g.pair(slot_lnf(nl));
            let dx = ln_backward(&dy, &xhat, rstd, &self.lnf_g.w, dg, db);
            axpy(&mut dh[p], 1.0, &dx);
        }
        for li in (0..nl).rev() {
            dh = self.layer_backward(li, &caches[li], dh, g);
        }
        let ids = &ex.ids[..h.len()];
        let (de, dp) = g.pair(0);
        for (p, (id, gr)) in ids.iter().zip(&dh).enumerate() {
            let t = (*id).min(c.vocab - 1) as usize;
            axpy(&mut de[t * d..(t + 1) * d], 1.0, gr);
            axpy(&mut dp[p * d..(p + 1) * d], 1.0, gr);
        }
        loss
    }

    /// One Adam step on the mean masked-token loss of `batch` (threaded like
    /// [`TrainModel::train_step`]). Returns the summed loss.
    pub fn pretrain_step(&mut self, batch: &[MlmExample], opt: &Adam) -> f32 {
        if batch.is_empty() {
            return 0.0;
        }
        let part = batch.len().div_ceil(SHARDS);
        let model = &*self;
        let parts: Vec<(Grads, f32)> = std::thread::scope(|s| {
            let hs: Vec<_> = batch
                .chunks(part)
                .map(|chunk| {
                    s.spawn(move || {
                        let mut g = Grads::zeros_like(model);
                        let loss = chunk.iter().map(|e| model.mlm_loss_into(e, &mut g)).sum();
                        (g, loss)
                    })
                })
                .collect();
            hs.into_iter()
                .map(|h| h.join().expect("pretraining thread panicked"))
                .collect()
        });
        let mut loss = 0.0;
        for (g, l) in &parts {
            g.add_to(self);
            loss += l;
        }
        self.adam_step(opt, batch.len());
        loss
    }

    /// Mean masked-token loss of `batch` without training (held-out text).
    pub fn mlm_eval(&self, batch: &[MlmExample]) -> f32 {
        let mut g = Grads::zeros_like(self);
        let total: f32 = batch.iter().map(|e| self.mlm_loss_into(e, &mut g)).sum();
        total / batch.len().max(1) as f32
    }

    /// Copies the encoder (embeddings, layers, final LayerNorm) of `other`, keeping this
    /// model's heads: a ranking model starts from a pretrained encoder.
    pub fn copy_encoder_from(&mut self, other: &TrainModel) -> Result<(), String> {
        if self.config != other.config {
            return Err(format!(
                "pretrained encoder has shape {:?}, this tier {:?}",
                other.config, self.config
            ));
        }
        self.emb = Param::new(other.emb.w.clone());
        self.pos = Param::new(other.pos.w.clone());
        self.layers = other.layers.clone();
        for l in &mut self.layers {
            for p in [
                &mut l.ln1_g,
                &mut l.ln1_b,
                &mut l.qkv_w,
                &mut l.qkv_b,
                &mut l.out_w,
                &mut l.out_b,
                &mut l.ln2_g,
                &mut l.ln2_b,
                &mut l.ff1_w,
                &mut l.ff1_b,
                &mut l.ff2_w,
                &mut l.ff2_b,
            ] {
                *p = Param::new(std::mem::take(&mut p.w));
            }
        }
        self.lnf_g = Param::new(other.lnf_g.w.clone());
        self.lnf_b = Param::new(other.lnf_b.w.clone());
        Ok(())
    }

    /// Writes the f32 weights (no optimizer state): a text header line, then every
    /// parameter in [`TrainModel::params`] order as little-endian f32.
    pub fn save_f32(&self, path: &std::path::Path) -> std::io::Result<()> {
        let c = self.config;
        let heads: Vec<&str> = self.heads.iter().map(|h| h.name.as_str()).collect();
        let mut out = format!(
            "rosfix-f32 1 tier={} vocab={} d={} layers={} heads={} ffn={} ctx={} out_heads={}\n",
            self.tier,
            c.vocab,
            c.d,
            c.layers,
            c.heads,
            c.ffn,
            c.ctx,
            heads.join(",")
        )
        .into_bytes();
        for p in self.params() {
            for w in &p.w {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        std::fs::write(path, out)
    }

    /// Reads a file written by [`TrainModel::save_f32`].
    pub fn load_f32(path: &std::path::Path) -> Result<TrainModel, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let nl = bytes
            .iter()
            .position(|b| *b == b'\n')
            .ok_or("not a rosfix f32 checkpoint")?;
        let header = std::str::from_utf8(&bytes[..nl]).map_err(|_| "bad header")?;
        let mut f = header.split(' ');
        if f.next() != Some("rosfix-f32") || f.next() != Some("1") {
            return Err(format!("{}: not a rosfix f32 checkpoint", path.display()));
        }
        let kv: std::collections::BTreeMap<&str, &str> =
            f.filter_map(|s| s.split_once('=')).collect();
        let num = |k: &str| -> Result<u32, String> {
            kv.get(k)
                .and_then(|v| v.parse().ok())
                .ok_or(format!("header lacks {k}"))
        };
        let config = Config {
            vocab: num("vocab")?,
            d: num("d")?,
            layers: num("layers")?,
            heads: num("heads")?,
            ffn: num("ffn")?,
            ctx: num("ctx")?,
        };
        config.validate()?;
        let heads: Vec<&str> = kv
            .get("out_heads")
            .map(|s| s.split(',').filter(|h| !h.is_empty()).collect())
            .unwrap_or_default();
        let tier = kv.get("tier").copied().unwrap_or("");
        let mut m = TrainModel::init(tier, config, &heads, 0);
        let mut data = bytes[nl + 1..].as_chunks::<4>().0.iter();
        for p in m.params_mut() {
            for w in &mut p.w {
                let b = data.next().ok_or("checkpoint is truncated")?;
                *w = f32::from_le_bytes(*b);
            }
        }
        if data.next().is_some() {
            return Err("checkpoint has trailing data".into());
        }
        Ok(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> TrainModel {
        let c = Config {
            vocab: 270,
            d: 8,
            layers: 2,
            heads: 2,
            ffn: 12,
            ctx: 12,
        };
        let mut m = TrainModel::init("t", c, &["rank"], 11);
        let mut r = Rng(5);
        for p in m.params_mut() {
            for w in &mut p.w {
                *w += 0.05 * r.normal();
            }
        }
        m
    }

    fn loss_of(m: &TrainModel, ex: &MlmExample) -> f32 {
        let mut g = Grads::zeros_like(m);
        m.mlm_loss_into(ex, &mut g)
    }

    /// Analytic masked-token gradients agree with central finite differences.
    #[test]
    fn mlm_gradients_match_finite_differences() {
        let ex = MlmExample {
            ids: vec![CLS, 97, MASK, 99, 3, MASK, 120],
            positions: vec![2, 5, 6],
            targets: vec![98, 100, 121],
        };
        let mut m = tiny();
        let mut g = Grads::zeros_like(&m);
        m.mlm_loss_into(&ex, &mut g);
        let mut checked = 0;
        for (gi, grad) in g.slots.iter().enumerate() {
            let picks: Vec<usize> = (0..grad.len())
                .filter(|&i| grad[i].abs() > 1e-4)
                .take(6)
                .collect();
            for i in picks {
                let eps = 1e-2f32;
                let orig = m.params_mut()[gi].w[i];
                m.params_mut()[gi].w[i] = orig + eps;
                let lp = loss_of(&m, &ex);
                m.params_mut()[gi].w[i] = orig - eps;
                let lm = loss_of(&m, &ex);
                m.params_mut()[gi].w[i] = orig;
                let num = (lp - lm) / (2.0 * eps);
                let a = grad[i];
                let err = (num - a).abs() / (num.abs().max(a.abs()).max(1e-3));
                assert!(
                    err < 0.08,
                    "group {gi} index {i}: analytic {a} vs numeric {num}"
                );
                checked += 1;
            }
        }
        assert!(checked > 60, "only {checked} gradient entries checked");
    }

    /// Pretraining lowers the masked-token loss on a repetitive toy language.
    #[test]
    fn pretraining_learns_a_toy_language() {
        let mut m = tiny();
        let opt = Adam {
            lr: 3e-3,
            ..Adam::default()
        };
        let mut rng = Rng(3);
        // Sequences "a b c d e f …" starting anywhere: each token predicts its neighbours.
        let seqs: Vec<Vec<u32>> = (0..8)
            .map(|s| {
                let mut v = vec![CLS];
                v.extend((0..10).map(|i| 97 + ((s + i) % 12) as u32));
                v
            })
            .collect();
        let held: Vec<MlmExample> = seqs.iter().map(|s| mask(s, 0.2, 270, &mut rng)).collect();
        let before = m.mlm_eval(&held);
        for _ in 0..150 {
            let batch: Vec<MlmExample> = seqs.iter().map(|s| mask(s, 0.2, 270, &mut rng)).collect();
            m.pretrain_step(&batch, &opt);
        }
        let after = m.mlm_eval(&held);
        assert!(after < 0.5 * before, "loss {before} -> {after}");
    }

    #[test]
    fn masking_never_hides_cls_and_hides_something() {
        let mut rng = Rng(1);
        for _ in 0..200 {
            let ids: Vec<u32> = std::iter::once(CLS).chain(97..105).collect();
            let ex = mask(&ids, 0.15, 8192, &mut rng);
            assert_eq!(ex.ids[0], CLS);
            assert!(!ex.positions.is_empty() && !ex.positions.contains(&0));
            for (&p, &t) in ex.positions.iter().zip(&ex.targets) {
                assert_eq!(ids[p], t);
            }
            assert!(ex.ids.iter().skip(1).all(|&t| t != CLS));
        }
    }

    #[test]
    fn f32_checkpoint_round_trips_and_seeds_an_encoder() {
        let m = tiny();
        let dir = std::env::temp_dir().join(format!("rosfix-f32-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.f32");
        m.save_f32(&path).unwrap();
        let back = TrainModel::load_f32(&path).unwrap();
        for (a, b) in m.params().iter().zip(back.params()) {
            assert_eq!(a.w, b.w);
        }
        let mut fresh = TrainModel::init("t", m.config, &["rank", "other"], 99);
        fresh.copy_encoder_from(&back).unwrap();
        assert_eq!(fresh.emb.w, m.emb.w);
        assert_eq!(fresh.layers[1].ff2_w.w, m.layers[1].ff2_w.w);
        assert_eq!(fresh.heads.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
