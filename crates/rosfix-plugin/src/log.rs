//! Debug lines a plugin writes while it runs. rosfix turns each into a W003 finding,
//! which is off by default: `[rules] W003 = "on"` in rosfix.toml shows them.

use std::cell::RefCell;

/// Lines kept per run; later lines are dropped.
pub const MAX_LINES: usize = 100;
/// Characters kept per line.
pub const MAX_CHARS: usize = 500;

thread_local! {
    // Per thread: a plugin is single-threaded, and host unit tests run in parallel.
    static LINES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Appends a debug line (multi-line text becomes several lines).
pub fn log(message: impl AsRef<str>) {
    LINES.with_borrow_mut(|lines| {
        for line in message.as_ref().lines() {
            if lines.len() >= MAX_LINES {
                break;
            }
            lines.push(line.chars().take(MAX_CHARS).collect());
        }
    });
}

/// `format!`-style [`log`]: `debug!("matched {} nodes", n)`.
#[macro_export]
macro_rules! debug {
    ($($arg:tt)*) => {
        $crate::log(::std::format!($($arg)*))
    };
}

/// Clears the buffer at the start of a run.
pub(crate) fn reset() {
    LINES.with_borrow_mut(Vec::clear);
}

/// Takes the lines written so far.
pub(crate) fn take() -> Vec<String> {
    LINES.with_borrow_mut(std::mem::take)
}
