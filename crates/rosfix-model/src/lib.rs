//! Runtime for rosfix's downloadable assist models (the nano / mini / base / large / xl
//! tiers).
//!
//! One engine, five shapes: every tier is the same int8 transformer encoder with a
//! different [`Config`]. Models only score inputs that rosfix builds from a finding and its
//! closed candidate set; they never generate text. CPU only (one thread up to base; large and
//! xl split big matrices over threads without changing a bit), no
//! dependencies, and bit-identical results on every platform (see [`net`]).

pub mod format;
pub mod net;
pub mod sha256;
pub mod tokenizer;
pub mod train;

pub use net::{Config, Model};
pub use tokenizer::Tokenizer;

/// The downloadable tiers. `builtin` (the 289-weight MLP) lives in rosfix itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Nano,
    Mini,
    Base,
    /// About 311 million numbers (311 MB int8): sized for GPU training.
    Large,
    /// About 1.02 billion numbers (1.03 GB int8): sized for GPU training.
    Xl,
}

impl Tier {
    pub const ALL: [Tier; 5] = [Tier::Nano, Tier::Mini, Tier::Base, Tier::Large, Tier::Xl];

    pub fn name(self) -> &'static str {
        match self {
            Tier::Nano => "nano",
            Tier::Mini => "mini",
            Tier::Base => "base",
            Tier::Large => "large",
            Tier::Xl => "xl",
        }
    }

    pub fn parse(s: &str) -> Option<Tier> {
        Tier::ALL.into_iter().find(|t| t.name() == s)
    }

    /// The fixed shape of each tier (8,192-token byte-level BPE vocabulary).
    pub fn config(self) -> Config {
        let (d, layers, heads, ffn, ctx) = match self {
            Tier::Nano => (128, 2, 2, 512, 128),
            Tier::Mini => (256, 4, 4, 1024, 256),
            Tier::Base => (512, 6, 8, 2048, 384),
            // Head width 64 like base; the widest row (ffn) stays far below the 2^17 columns
            // an i32 int8 dot product can hold.
            Tier::Large => (1024, 24, 16, 4096, 512),
            Tier::Xl => (2048, 20, 16, 8192, 512),
        };
        Config {
            vocab: 8192,
            d,
            layers,
            heads,
            ffn,
            ctx,
        }
    }
}
