//! Number and date formats in the reader's locale, through the browser's Intl.

use js_sys::{Date, Object, Reflect};
use wasm_bindgen::JsValue;

pub fn num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn count(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", num(n), if n == 1 { one } else { many })
}

fn opts(pairs: &[(&str, &str)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        let _ = Reflect::set(&o, &JsValue::from_str(k), &JsValue::from_str(v));
    }
    o.into()
}

fn date_of(ts: u64) -> Date {
    Date::new(&JsValue::from_f64(ts as f64 * 1000.0))
}

/// "9 Dec 2026, 14:05"
pub fn when(ts: u64) -> String {
    if ts == 0 {
        return "-".into();
    }
    date_of(ts)
        .to_locale_string(
            "default",
            &opts(&[("dateStyle", "medium"), ("timeStyle", "short")]),
        )
        .into()
}

/// "9 Dec"
pub fn day(ts: u64) -> String {
    date_of(ts)
        .to_locale_date_string("default", &opts(&[("month", "short"), ("day", "numeric")]))
        .into()
}

/// "14:05"
pub fn time(ts: u64) -> String {
    date_of(ts)
        .to_locale_time_string_with_options(
            "default",
            &opts(&[("hour", "2-digit"), ("minute", "2-digit")]),
        )
        .into()
}

pub fn now() -> u64 {
    (Date::now() / 1000.0) as u64
}

pub fn ago(ts: u64) -> String {
    let s = now().saturating_sub(ts);
    match s {
        0..90 => "just now".into(),
        90..5400 => format!("{} min ago", (s + 30) / 60),
        5400..129_600 => format!("{} h ago", (s + 1800) / 3600),
        _ => format!("{} days ago", (s + 43_200) / 86_400),
    }
}

pub fn ms(v: u64) -> String {
    if v >= 1000 {
        format!("{:.1} s", v as f64 / 1000.0)
    } else {
        format!("{} ms", num(v))
    }
}

pub fn period(p: &str) -> String {
    match p.trim_end_matches('d').parse::<u32>() {
        Ok(d) if p != "all" => format!("last {d} days"),
        _ => "all recorded runs".into(),
    }
}

/// The last path component: the workspace's folder name.
pub fn base(p: &str) -> String {
    p.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("workspace")
        .to_string()
}

pub fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
