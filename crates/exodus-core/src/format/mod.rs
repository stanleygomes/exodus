//! Text formatters for the editor and the terminal selection (owner,
//! 2026-12-19: the "format" of the Solomon dev tools, inside the flow).
//! JSON is ours and keeps numbers, escapes and key order exactly as
//! written; the other languages reuse well-tested formatters ([`Lang`]).

pub mod json;
pub mod jwt;
mod lang;
pub mod peek;

pub use lang::{Lang, minify, pretty};

/// Where and why a text could not be formatted. `line` and `col` count
/// from 1; `col` counts characters, not bytes.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind} at line {line}, column {col}")]
pub struct FormatError {
    /// Line of the problem.
    pub line: usize,
    /// Column of the problem.
    pub col: usize,
    /// What is wrong.
    pub kind: ErrorKind,
}

/// What is wrong with the text.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErrorKind {
    /// A character that does not fit there.
    #[error("unexpected character {0:?}")]
    Unexpected(char),
    /// The text ends in the middle of a value.
    #[error("unexpected end of text")]
    UnexpectedEnd,
    /// A string with a raw control character or a bad escape.
    #[error("invalid string")]
    BadString,
    /// A malformed number.
    #[error("invalid number")]
    BadNumber,
    /// Something after the value.
    #[error("text after the value")]
    TrailingText,
    /// Nesting deeper than the limit.
    #[error("nesting too deep")]
    TooDeep,
    /// A syntax error as the formatter of the language reports it
    /// (English, from the library).
    #[error("{0}")]
    Syntax(String),
}

impl FormatError {
    /// The error `kind` at byte `offset` of `text`.
    #[must_use]
    pub fn at(text: &str, offset: usize, kind: ErrorKind) -> Self {
        let before = text.get(..offset.min(text.len())).unwrap_or(text);
        let line = before.matches('\n').count() + 1;
        let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
        Self { line, col, kind }
    }
}

/// Indentation of the formatted text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indent {
    /// This many spaces per level.
    Spaces(u8),
    /// One tab per level.
    Tab,
}

impl Indent {
    fn push(self, out: &mut String, depth: usize) {
        for _ in 0..depth {
            match self {
                Self::Spaces(n) => (0..n).for_each(|_| out.push(' ')),
                Self::Tab => out.push('\t'),
            }
        }
    }
}
