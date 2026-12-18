//! Chooses the assist model: the built-in ranker (default) or a downloadable tier.
//!
//! `--model` takes `builtin`, a tier name (`nano`, `mini`, `base`) or a path to a `.rfm`
//! file. A tier name only loads a file from the model directory whose SHA-256 is listed in
//! [`RELEASED`], so a swapped or damaged download is refused. An explicit path is the user's
//! own choice; its hash is shown in the model name. Any failure is reported and rosfix falls
//! back to the built-in ranker, so `--assist` never stops working.

use super::{Query, Ranker, learned::LearnedRanker};
use rosfix_model::{Model, Tier, format};
use std::path::{Path, PathBuf};

/// A released tier file: where `rosfix model pull` downloads it from, and the size and SHA-256
/// it must have.
#[derive(Debug, Clone, Copy)]
pub struct Release {
    pub tier: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    /// An `https://huggingface.co/SohamW11/rosfix-assist/resolve/<revision>/…` or
    /// `https://github.com/SohamWalam11/RosFix/releases/download/…` URL.
    pub url: &'static str,
}

/// Every released tier file. Empty until the first tier passes the evaluation gate and is
/// published; until then tiers can only be tried by path.
pub const RELEASED: &[Release] = &[];

/// The release of `tier`, if there is one.
pub fn release(tier: &str) -> Option<&'static Release> {
    RELEASED.iter().find(|r| r.tier == tier)
}

/// The scoring head a tier must have for ranking.
pub const RANK_HEAD: &str = "rank";

/// Where tier files are installed: `<cache>/models`, with rosfix's cache root
/// (`ROSFIX_CACHE_DIR`, else `$XDG_CACHE_HOME/rosfix`, `%LOCALAPPDATA%\rosfix` or
/// `~/.cache/rosfix`).
pub fn model_dir() -> Option<PathBuf> {
    crate::pack::cache_root().map(|r| r.join("models"))
}

/// What is installed for a tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    Missing,
    /// The file of the tier's release.
    Released {
        sha256: String,
    },
    /// A valid model file that is not the released one (it loads only by path).
    Other {
        sha256: String,
    },
    Damaged(String),
}

/// The state of `<dir>/<tier>.rfm`.
pub fn installed_in(dir: &Path, tier: Tier) -> Installed {
    let path = dir.join(format!("{}.rfm", tier.name()));
    if !path.is_file() {
        return Installed::Missing;
    }
    match format::load(&path) {
        Ok((_, sha)) if release(tier.name()).is_some_and(|r| r.sha256 == sha) => {
            Installed::Released { sha256: sha }
        }
        Ok((_, sha)) => Installed::Other { sha256: sha },
        Err(e) => Installed::Damaged(e),
    }
}

/// Checks a downloaded file against `release` (size, SHA-256, model format, tier and rank
/// head) and moves it to `<dir>/<tier>.rfm`, replacing any previous file. The download is
/// deleted if it does not match.
pub fn install_into(dir: &Path, release: &Release, downloaded: &Path) -> Result<PathBuf, String> {
    let check = || -> Result<(), String> {
        let bytes =
            std::fs::read(downloaded).map_err(|e| format!("{}: {e}", downloaded.display()))?;
        if bytes.len() as u64 != release.bytes {
            return Err(format!(
                "downloaded {} bytes, the release has {}",
                bytes.len(),
                release.bytes
            ));
        }
        let (model, sha) = format::from_bytes(&bytes)?;
        if sha != release.sha256 {
            return Err(format!(
                "SHA-256 {sha} does not match the release ({})",
                release.sha256
            ));
        }
        if model.tier != release.tier {
            return Err(format!(
                "the file is a `{}` model, not `{}`",
                model.tier, release.tier
            ));
        }
        if model.head(RANK_HEAD).is_none() {
            return Err(format!("the model has no `{RANK_HEAD}` head"));
        }
        Ok(())
    };
    if let Err(e) = check() {
        let _ = std::fs::remove_file(downloaded);
        return Err(e);
    }
    let dest = dir.join(format!("{}.rfm", release.tier));
    std::fs::rename(downloaded, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(dest)
}

/// Stored numbers of a tier with its rank head.
fn tier_params(t: Tier) -> u64 {
    let c = t.config();
    c.params() + u64::from(c.d) + 1
}

fn millions(n: u64) -> String {
    format!("{:.2} M", n as f64 / 1e6)
}

/// `rosfix model list`.
pub fn list_text() -> String {
    let dir = model_dir();
    let mut s =
        String::from("Assist models (use one with `rosfix fix --assist --model <name>`):\n\n");
    s += &format!(
        "  {:<8} {:>9}  {:<13} {}\n",
        "name", "numbers", "status", "installed"
    );
    s += &format!(
        "  {:<8} {:>9}  {:<13} {}\n",
        "builtin", "321", "built in", "-"
    );
    for t in Tier::ALL {
        let status = if release(t.name()).is_some() {
            "released"
        } else {
            "not released"
        };
        let inst = match dir.as_deref().map(|d| installed_in(d, t)) {
            None | Some(Installed::Missing) => "no".to_string(),
            Some(Installed::Released { .. }) => "yes".to_string(),
            Some(Installed::Other { sha256 }) => format!(
                "a file that is not the release (sha256 {}); it loads only by path",
                &sha256[..12]
            ),
            Some(Installed::Damaged(e)) => format!("damaged: {e}"),
        };
        s += &format!(
            "  {:<8} {:>9}  {:<13} {inst}\n",
            t.name(),
            millions(tier_params(t)),
            status
        );
    }
    match &dir {
        Some(d) => s += &format!("\nModel directory: {}\n", d.display()),
        None => s += "\nNo cache directory: set ROSFIX_CACHE_DIR.\n",
    }
    if RELEASED.is_empty() {
        s += "No tier has been released yet: none beats the built-in ranker in every evaluation fold\n\
              (rosfix docs models). A model file can still be tried with `--model <path>`.\n";
    } else {
        s += "Download a released tier with `rosfix model pull <name>`.\n";
    }
    s
}

/// `rosfix model pull <tier>`: downloads a released tier through the network helper, checks
/// it and installs it. Returns what was done.
pub fn pull(name: &str, show_requests: bool) -> Result<String, String> {
    if name == "builtin" {
        return Ok("the built-in model is part of rosfix; there is nothing to download".into());
    }
    let tier = Tier::parse(name)
        .ok_or_else(|| format!("unknown model `{name}` (tiers: nano, mini, base, large, xl)"))?;
    let rel = release(tier.name()).ok_or_else(|| {
        format!(
            "`{name}` has not been released: no tier beats the built-in ranker in every \
             evaluation fold yet (rosfix docs models). To try a model file anyway, pass its \
             path to --model."
        )
    })?;
    let dir =
        model_dir().ok_or("no cache directory to install models in (set ROSFIX_CACHE_DIR)")?;
    if let Installed::Released { .. } = installed_in(&dir, tier) {
        return Ok(format!(
            "{name} is already installed ({})",
            dir.join(format!("{name}.rfm")).display()
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!(".{name}.rfm.part"));
    if show_requests {
        eprintln!("rosfix: download: {}", rel.url);
    }
    let req = super::online::FetchRequest {
        files: vec![super::online::FileRequest {
            url: rel.url.to_string(),
            dest: part.clone(),
            max_bytes: rel.bytes,
            user_url: false,
        }],
        ..Default::default()
    };
    let resp = super::online::run_helper(&req, std::time::Duration::from_secs(1800))?;
    let got = resp
        .files
        .get(rel.url)
        .cloned()
        .unwrap_or_else(|| super::online::FileResult {
            bytes: 0,
            error: Some(resp.errors.join("; ")),
        });
    if let Some(e) = got.error {
        let _ = std::fs::remove_file(&part);
        return Err(format!("downloading {name}: {e}"));
    }
    let path = install_into(&dir, rel, &part)?;
    Ok(format!(
        "installed {name} ({} bytes, sha256 {}) to {}",
        rel.bytes,
        &rel.sha256[..12],
        path.display()
    ))
}

/// The model for `spec` (None = built-in).
pub fn load(spec: Option<&str>) -> Result<Box<dyn Ranker>, String> {
    match spec.unwrap_or("builtin") {
        "builtin" | "learned" => Ok(Box::new(LearnedRanker::new())),
        s => match Tier::parse(s) {
            Some(tier) => load_tier(tier),
            None => {
                let (m, sha) = format::load(Path::new(s))?;
                Ok(Box::new(TierRanker::new(m, &sha)?))
            }
        },
    }
}

fn load_tier(tier: Tier) -> Result<Box<dyn Ranker>, String> {
    let dir = model_dir().ok_or("no cache directory to look for models in")?;
    let path = dir.join(format!("{}.rfm", tier.name()));
    if !path.is_file() {
        let hint = if release(tier.name()).is_some() {
            format!("run `rosfix model pull {}`", tier.name())
        } else {
            "it has not been released yet, so pass a .rfm path to try one".to_string()
        };
        return Err(format!(
            "no {} model installed (expected {}); {hint}",
            tier.name(),
            path.display()
        ));
    }
    let (m, sha) = format::load(&path)?;
    if !release(tier.name()).is_some_and(|r| r.sha256 == sha) {
        return Err(format!(
            "{} is not a released rosfix {} model (sha256 {sha}); pass its path to --model to use it anyway",
            path.display(),
            tier.name()
        ));
    }
    Ok(Box::new(TierRanker::new(m, &sha)?))
}

/// The text a tier scores for one (finding, candidate) pair. Training must build its inputs
/// with this same function, exactly as the built-in ranker shares `learned::features`.
///
/// The wrong text and the candidate come first, then the short facts, then the source lines,
/// the finding's message and the dependencies: a tier whose context is shorter than the text
/// (nano: 128 tokens) loses the end, never the names it compares.
pub fn input_text(q: &Query, candidate: &str) -> String {
    format!(
        "[RULE] {} [CUR] {} [CAND] {candidate} [DISTRO] {} [PKG] {} [SEV] {} [CTX] {} [MSG] {} [DEPS] {}",
        q.rule, q.current, q.distro, q.package, q.severity, q.context, q.message, q.deps
    )
}

/// A downloadable tier used as a ranker (cross-encoder: one forward pass per candidate).
///
/// A tier trained as a residual on the built-in ranker (`"residual_on": "builtin"` in its
/// metadata, written by `rosfix-tier train --base-scores`) scores candidates as the built-in
/// score plus its own, exactly as it was trained and evaluated.
pub struct TierRanker {
    model: Model,
    name: String,
    base: Option<LearnedRanker>,
}

impl TierRanker {
    pub fn new(model: Model, sha256: &str) -> Result<Self, String> {
        if model.head(RANK_HEAD).is_none() {
            return Err(format!("model `{}` has no `{RANK_HEAD}` head", model.tier));
        }
        let residual = serde_json::from_str::<serde_json::Value>(&model.meta)
            .ok()
            .and_then(|v| v["residual_on"].as_str().map(str::to_string))
            .unwrap_or_default();
        let base = match residual.as_str() {
            "" => None,
            "builtin" => Some(LearnedRanker::new()),
            other => {
                return Err(format!(
                    "model `{}` is a residual on `{other}`, which this rosfix does not have",
                    model.tier
                ));
            }
        };
        let plus = if base.is_some() { "+builtin" } else { "" };
        let name = format!("{}{plus}@{}", model.tier, &sha256[..sha256.len().min(8)]);
        Ok(TierRanker { model, name, base })
    }
}

impl Ranker for TierRanker {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn score(&self, q: &Query) -> Option<Vec<f32>> {
        if q.candidates.is_empty() {
            return None;
        }
        let own: Vec<f32> = q
            .candidates
            .iter()
            .map(|c| self.model.score(RANK_HEAD, &input_text(q, c)))
            .collect::<Option<_>>()?;
        match &self.base {
            None => Some(own),
            Some(b) => {
                let base = b.score(q)?;
                Some(own.iter().zip(&base).map(|(a, b)| a + b).collect())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rosfix_model::{Config, Tokenizer, net};

    fn tiny(heads: &[&str]) -> Model {
        let c = Config {
            vocab: 300,
            d: 16,
            layers: 1,
            heads: 2,
            ffn: 32,
            ctx: 64,
        };
        net::random("test", c, Tokenizer::new(Vec::new()), heads, 9)
    }

    fn query(c: &[String]) -> Query<'_> {
        Query {
            rule: "P003",
            current: "max_velocty",
            candidates: c,
            context: "max_velocty: 0.26",
            distro: "jazzy",
            package: "robot",
            deps: "rclcpp",
            severity: "warning",
            message: "`max_velocty` is not declared by node `/driver`",
        }
    }

    #[test]
    fn default_and_builtin_are_the_compiled_in_ranker() {
        assert_eq!(load(None).unwrap().name(), "learned");
        assert_eq!(load(Some("builtin")).unwrap().name(), "learned");
    }

    #[test]
    fn tier_names_need_a_released_file() {
        // Nothing is released yet: a tier name must fail (missing or unlisted file).
        assert!(RELEASED.is_empty());
        for t in ["nano", "mini", "base", "large", "xl"] {
            assert!(load(Some(t)).is_err(), "{t} loaded without a release");
        }
    }

    #[test]
    fn explicit_file_scores_every_candidate() {
        let dir = std::env::temp_dir().join(format!("rosfix-registry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.rfm");
        let sha = format::save(&good, &tiny(&["rank"])).unwrap();
        let r = load(Some(good.to_str().unwrap())).unwrap();
        assert_eq!(r.name(), format!("test@{}", &sha[..8]));
        let c: Vec<String> = ["max_velocity", "min_velocity", "max_accel"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let s = r.score(&query(&c)).unwrap();
        assert_eq!(s.len(), 3);
        assert!(s.iter().all(|v| v.is_finite()));
        assert_eq!(s, r.score(&query(&c)).unwrap(), "scores are deterministic");
        assert!(r.score(&query(&[])).is_none());

        let no_head = dir.join("nohead.rfm");
        format::save(&no_head, &tiny(&["confidence"])).unwrap();
        assert!(
            load(Some(no_head.to_str().unwrap()))
                .err()
                .unwrap()
                .contains("rank")
        );
        assert!(load(Some(dir.join("missing.rfm").to_str().unwrap())).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rosfix-models-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A download is installed only with the released size, hash, tier and rank head; a bad
    /// download is deleted and the installed file is left alone.
    #[test]
    fn install_checks_the_download_against_the_release() {
        let dir = temp_dir("install");
        let good = format::to_bytes(&tiny(&["rank"]));
        let sha = format::from_bytes(&good).unwrap().1;
        let rel = Release {
            tier: "test",
            sha256: Box::leak(sha.clone().into_boxed_str()),
            bytes: good.len() as u64,
            url: "https://huggingface.co/SohamW11/rosfix-assist/resolve/main/test.rfm",
        };
        let part = dir.join(".test.rfm.part");
        let reject = |bytes: &[u8], r: &Release, why: &str| {
            std::fs::write(&part, bytes).unwrap();
            let e = install_into(&dir, r, &part).unwrap_err();
            assert!(e.contains(why), "{e}");
            assert!(!part.exists(), "a rejected download is deleted");
            assert!(!dir.join("test.rfm").exists());
        };
        let mut flipped = good.clone();
        flipped[40] ^= 1;
        reject(&good[..good.len() - 1], &rel, "bytes");
        // A corrupted download fails the file's own checksum trailer ...
        reject(&flipped, &rel, "damaged");
        // ... and a valid model file that is not the released one fails the release hash.
        let swapped = format::to_bytes(&net::random(
            "test",
            tiny(&[]).config,
            Tokenizer::new(Vec::new()),
            &["rank"],
            10,
        ));
        assert_eq!(swapped.len(), good.len());
        reject(&swapped, &rel, "does not match the release");
        let other_tier = Release {
            tier: "nano",
            ..rel
        };
        reject(&good, &other_tier, "not `nano`");
        let no_head = format::to_bytes(&tiny(&["confidence"]));
        let sha2 = format::from_bytes(&no_head).unwrap().1;
        let r2 = Release {
            sha256: Box::leak(sha2.into_boxed_str()),
            bytes: no_head.len() as u64,
            ..rel
        };
        reject(&no_head, &r2, "rank");

        std::fs::write(&part, &good).unwrap();
        let path = install_into(&dir, &rel, &part).unwrap();
        assert_eq!(path, dir.join("test.rfm"));
        assert_eq!(format::load(&path).unwrap().1, sha);
        assert!(!part.exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn installed_state_of_a_tier_file() {
        let dir = temp_dir("state");
        assert_eq!(installed_in(&dir, Tier::Nano), Installed::Missing);
        let m = net::random(
            "nano",
            tiny(&[]).config,
            Tokenizer::new(Vec::new()),
            &["rank"],
            3,
        );
        let sha = format::save(&dir.join("nano.rfm"), &m).unwrap();
        // Nothing is released, so a valid file is "another file", loadable only by path.
        assert_eq!(
            installed_in(&dir, Tier::Nano),
            Installed::Other { sha256: sha }
        );
        std::fs::write(dir.join("mini.rfm"), b"not a model").unwrap();
        assert!(matches!(
            installed_in(&dir, Tier::Mini),
            Installed::Damaged(_)
        ));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pull_refuses_what_is_not_released() {
        assert!(RELEASED.is_empty());
        let e = pull("nano", false).unwrap_err();
        assert!(
            e.contains("has not been released") && e.contains("--model"),
            "{e}"
        );
        assert!(pull("huge", false).unwrap_err().contains("unknown model"));
        assert!(
            pull("builtin", false)
                .unwrap()
                .contains("nothing to download")
        );
    }

    #[test]
    fn list_shows_every_model() {
        let s = list_text();
        for name in [
            "builtin",
            "nano",
            "mini",
            "base",
            "not released",
            "1.46 M",
            "5.32 M",
        ] {
            assert!(s.contains(name), "{name} missing from:\n{s}");
        }
    }

    /// A residual tier adds the built-in score; with a zero head it equals the built-in
    /// ranker exactly. An unknown base is refused.
    #[test]
    fn residual_tier_adds_the_builtin_score() {
        let c: Vec<String> = ["max_velocity", "min_velocity", "max_accel"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut m = tiny(&["rank"]);
        m.meta = r#"{"residual_on":"builtin"}"#.to_string();
        for h in &mut m.heads {
            h.w.iter_mut().for_each(|w| *w = 0.0);
            h.b = 0.0;
        }
        let r = TierRanker::new(m.clone(), "0123456789abcdef").unwrap();
        assert_eq!(r.name(), "test+builtin@01234567");
        let builtin = LearnedRanker::new().score(&query(&c)).unwrap();
        assert_eq!(r.score(&query(&c)).unwrap(), builtin);

        m.meta = r#"{"residual_on":"teacher"}"#.to_string();
        assert!(TierRanker::new(m, "00").err().unwrap().contains("teacher"));
    }
}
