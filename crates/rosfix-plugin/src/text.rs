//! Positions in file text. rosfix counts lines and columns from 1, and columns in
//! characters (not bytes), so a finding lands on the right spot in non-ASCII files.

use crate::{At, File};

impl At {
    /// A location: `path`, 1-based `line` and 1-based `column` in characters.
    pub fn new(path: impl Into<String>, line: usize, column: usize) -> Self {
        At {
            path: path.into(),
            line,
            column,
        }
    }
}

impl File {
    /// The lines of the file with their 1-based numbers (line endings removed).
    pub fn lines(&self) -> impl Iterator<Item = (usize, &str)> {
        self.text.lines().enumerate().map(|(i, l)| (i + 1, l))
    }

    /// The location of byte `offset` in the text. Offsets past the end point just after
    /// the last character; an offset inside a multi-byte character points at it.
    pub fn at_byte(&self, offset: usize) -> At {
        let mut end = offset.min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        let before = &self.text[..end];
        let line_start = before.rfind('\n').map_or(0, |i| i + 1);
        At {
            path: self.path.clone(),
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    }

    /// The location of every (non-overlapping) occurrence of `needle`.
    pub fn find<'a>(&'a self, needle: &'a str) -> impl Iterator<Item = At> + 'a {
        self.text
            .match_indices(needle)
            .filter(move |_| !needle.is_empty())
            .map(move |(i, _)| self.at_byte(i))
    }

    /// The text of 1-based line `line` (line ending removed), if the file has it.
    pub fn line_text(&self, line: usize) -> Option<&str> {
        self.text.lines().nth(line.checked_sub(1)?)
    }

    /// Every maximal run of characters matching `pred`, with its byte range. For example
    /// `file.tokens(|c| c.is_ascii_digit() || c == '.')` yields `10.0.0.7` as one token.
    /// Pass the range to [`span`](Self::span) for a location or a fix.
    pub fn tokens<'a>(
        &'a self,
        pred: impl Fn(char) -> bool + 'a,
    ) -> impl Iterator<Item = Token<'a>> + 'a {
        let text = self.text.as_str();
        let mut chars = text.char_indices().peekable();
        std::iter::from_fn(move || {
            while chars.peek().is_some_and(|&(_, c)| !pred(c)) {
                chars.next();
            }
            let (start, _) = *chars.peek()?;
            let mut end = start;
            while let Some(&(i, c)) = chars.peek() {
                if !pred(c) {
                    break;
                }
                end = i + c.len_utf8();
                chars.next();
            }
            Some(Token {
                text: &text[start..end],
                start,
                end,
            })
        })
    }

    /// The locations of both ends of byte range `start..end`: where it starts and
    /// just after it ends, as [`Fix::replace`](crate::Fix::replace) takes them.
    pub fn span(&self, start: usize, end: usize) -> (At, At) {
        (self.at_byte(start), self.at_byte(end))
    }
}

/// A run of characters found by [`File::tokens`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token<'a> {
    /// The text.
    pub text: &'a str,
    /// Byte offset of its first character.
    pub start: usize,
    /// Byte offset just after it.
    pub end: usize,
}

#[cfg(test)]
mod tests {
    use crate::{File, FileKind};

    fn file(text: &str) -> File {
        File {
            path: "f.yaml".into(),
            kind: FileKind::ParamYaml,
            text: text.into(),
        }
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        let f = file("a: 1\r\nnamé: 10.0.0.7\n");
        let at: Vec<_> = f.find("10.0").collect();
        assert_eq!(at.len(), 1);
        assert_eq!((at[0].line, at[0].column), (2, 7));
        assert_eq!(at[0].path, "f.yaml");
    }

    #[test]
    fn at_byte_handles_ends_and_char_boundaries() {
        let f = file("é\nx");
        assert_eq!((f.at_byte(0).line, f.at_byte(0).column), (1, 1));
        // Byte 1 is inside `é`: it points at the character.
        assert_eq!((f.at_byte(1).line, f.at_byte(1).column), (1, 1));
        assert_eq!((f.at_byte(3).line, f.at_byte(3).column), (2, 1));
        assert_eq!((f.at_byte(99).line, f.at_byte(99).column), (2, 2));
    }

    #[test]
    fn lines_are_numbered_from_one() {
        let f = file("a\r\nb\n");
        assert_eq!(f.lines().collect::<Vec<_>>(), [(1, "a"), (2, "b")]);
        assert_eq!(f.find("").count(), 0);
        assert_eq!(f.line_text(2), Some("b"));
        assert_eq!(f.line_text(0), None);
        assert_eq!(f.line_text(3), None);
    }

    #[test]
    fn tokens_are_maximal_runs_and_spans_locate_them() {
        let f = file("host: 10.0.0.7\né: 1.2\n");
        let toks: Vec<_> = f
            .tokens(|c| c.is_ascii_digit() || c == '.')
            .map(|t| t.text)
            .collect();
        assert_eq!(toks, ["10.0.0.7", "1.2"]);
        let t = f.tokens(|c| c.is_ascii_digit() || c == '.').nth(1).unwrap();
        let (a, b) = f.span(t.start, t.end);
        assert_eq!((a.line, a.column, b.line, b.column), (2, 4, 2, 7));
        assert_eq!(f.tokens(|_| false).count(), 0);
    }
}
