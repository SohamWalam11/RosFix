//! The ways people get a name wrong (typos, abbreviations, dropped or swapped words,
//! camelCase, plurals), applied by `rosfix-bench --tier-cases` to real names at their real
//! sites. Seeded: the same seed gives the same corruption.

#![allow(dead_code)]

// ---------------------------------------------------------------------------- rng

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn normal(&mut self) -> f32 {
        let (u, v) = (self.unit().max(1e-7), self.unit());
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * v).cos()
    }
}

// ---------------------------------------------------------------------------- corruptions

const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz_";

pub fn typo(s: &str, rng: &mut Rng) -> String {
    let mut c: Vec<char> = s.chars().collect();
    if c.len() < 3 {
        return s.to_string();
    }
    let i = 1 + rng.below(c.len() - 1);
    match rng.below(4) {
        0 => {
            c.remove(i);
        }
        1 => c.insert(i, LETTERS[rng.below(LETTERS.len() - 1)] as char),
        2 => c[i] = LETTERS[rng.below(LETTERS.len() - 1)] as char,
        _ => {
            if i + 1 < c.len() {
                c.swap(i, i + 1);
            } else {
                c.swap(i - 1, i);
            }
        }
    }
    c.into_iter().collect()
}

pub fn words(s: &str) -> Vec<String> {
    s.split('_').map(str::to_string).collect()
}

pub fn abbreviate(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    let idx: Vec<usize> = (0..w.len()).filter(|i| w[*i].len() >= 4).collect();
    if idx.is_empty() {
        return s.to_string();
    }
    for _ in 0..1 + rng.below(2) {
        let i = idx[rng.below(idx.len())];
        let full = w[i].clone();
        let known: Vec<&str> = rosfix::assist::lexical::ABBREV
            .iter()
            .filter(|(a, f)| *f == full && a.len() < full.len())
            .map(|(a, _)| *a)
            .collect();
        w[i] = if !known.is_empty() && rng.below(3) > 0 {
            known[rng.below(known.len())].to_string()
        } else {
            full.chars().take(3 + rng.below(2)).collect()
        };
    }
    w.join("_")
}

pub fn drop_word(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    if w.len() < 3 {
        return s.to_string();
    }
    w.remove(rng.below(w.len()));
    w.join("_")
}

pub fn swap_words(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    if w.len() < 2 {
        return s.to_string();
    }
    let i = rng.below(w.len() - 1);
    w.swap(i, i + 1);
    w.join("_")
}

pub fn camel(s: &str, _rng: &mut Rng) -> String {
    let mut out = String::new();
    for (i, w) in words(s).iter().enumerate() {
        let mut ch = w.chars();
        match (i, ch.next()) {
            (0, Some(f)) => {
                out.push(f);
                out.extend(ch);
            }
            (_, Some(f)) => {
                out.extend(f.to_uppercase());
                out.extend(ch);
            }
            _ => {}
        }
    }
    out
}

pub fn plural(s: &str, rng: &mut Rng) -> String {
    let mut w = words(s);
    let i = rng.below(w.len());
    if w[i].ends_with('s') && w[i].len() > 3 {
        w[i].pop();
    } else {
        w[i].push('s');
    }
    w.join("_")
}

pub fn abbrev_typo(s: &str, rng: &mut Rng) -> String {
    let a = abbreviate(s, rng);
    typo(&a, rng)
}

pub fn double_typo(s: &str, rng: &mut Rng) -> String {
    let a = typo(s, rng);
    typo(&a, rng)
}

pub type Op = (&'static str, fn(&str, &mut Rng) -> String);
pub const OPS: &[Op] = &[
    ("typo", typo),
    ("double_typo", double_typo),
    ("abbreviation", abbreviate),
    ("abbrev+typo", abbrev_typo),
    ("dropped_word", drop_word),
    ("swapped_words", swap_words),
    ("camelCase", camel),
    ("plural", plural),
];
