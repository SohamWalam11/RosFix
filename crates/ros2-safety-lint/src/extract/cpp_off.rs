//! Stand-in for the C++ extractor in builds without the `cpp` feature (the
//! browser build): C++ files are not selected, so they produce no facts.

use crate::facts::CodeFacts;
use crate::source::FileId;

pub fn is_relevant(_text: &str) -> bool {
    false
}

pub fn extract(_file: FileId, _src: &str) -> Result<CodeFacts, String> {
    Err("this build of rosfix has no C++ support (feature `cpp`)".into())
}
