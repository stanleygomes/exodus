//! Scoring and highlight ranges.

use std::ops::Range;

use super::FieldMatch;
use super::item::{Field, Item, char_bit, lowercase};

const WORD_PREFIX: u32 = 100;
const WORD_START_BONUS: u32 = 20;
const WHOLE_WORD_BONUS: u32 = 10;
const INSIDE_WORD: u32 = 40;
const SUBSEQUENCE: u32 = 10;

/// A lowercased query word with its character mask.
pub(super) struct Term {
    text: String,
    mask: u64,
}

pub(super) fn terms(query: &str) -> Vec<Term> {
    lowercase(query)
        .split_whitespace()
        .map(|w| Term {
            mask: w.chars().fold(0, |m, c| m | char_bit(c)),
            text: w.to_owned(),
        })
        .collect()
}

/// Where a term matched in a field.
enum Located {
    Span {
        start: usize,
        end: usize,
        score: u32,
    },
    Subsequence {
        score: u32,
    },
}

impl Located {
    fn score(&self) -> u32 {
        match self {
            Self::Span { score, .. } | Self::Subsequence { score } => *score,
        }
    }
}

/// Total score of an item, or `None` if some term matches nowhere.
/// No terms = everything matches with score 0.
pub(super) fn score_item(item: &Item, terms: &[Term]) -> Option<u32> {
    let mut total = 0;
    for term in terms {
        if term.mask & !item.mask() != 0 {
            return None;
        }
        let best = item
            .fields
            .iter()
            .filter_map(|f| locate(f, term).map(|l| l.score() * f.weight / 10))
            .max()?;
        total += best;
    }
    Some(total + if terms.is_empty() { 0 } else { item.boost() })
}

/// Highlight ranges for an item that already matched.
pub(super) fn matches(item: &Item, terms: &[Term]) -> Vec<FieldMatch> {
    let mut out = Vec::new();
    for field in &item.fields {
        let mut ranges = Vec::new();
        for term in terms {
            match locate(field, term) {
                Some(Located::Span { start, end, .. }) => ranges.push(start..end),
                Some(Located::Subsequence { .. }) => ranges.extend(subsequence(field, term)),
                None => {}
            }
        }
        if !ranges.is_empty() {
            out.push(FieldMatch {
                field: field.kind,
                ranges: merge(ranges),
            });
        }
    }
    out
}

fn locate(field: &Field, term: &Term) -> Option<Located> {
    if term.mask & !field.mask != 0 {
        return None;
    }
    if let Some(found) = find_substring(field, &term.text) {
        return Some(found);
    }
    if field.fuzzy() && is_subsequence(&field.lower, &term.text) {
        return Some(Located::Subsequence { score: SUBSEQUENCE });
    }
    None
}

/// First occurrence at a word start, else the first one inside a word.
fn find_substring(field: &Field, term: &str) -> Option<Located> {
    let lower = &field.lower;
    let mut inside = None;
    for (start, _) in lower.match_indices(term) {
        let end = start + term.len();
        if at_word_start(lower, start) {
            let mut score = WORD_PREFIX;
            if start == 0 {
                score += WORD_START_BONUS;
            }
            if lower[end..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric())
            {
                score += WHOLE_WORD_BONUS;
            }
            return Some(Located::Span { start, end, score });
        }
        inside.get_or_insert(Located::Span {
            start,
            end,
            score: INSIDE_WORD,
        });
    }
    inside
}

fn at_word_start(text: &str, pos: usize) -> bool {
    text[..pos]
        .chars()
        .next_back()
        .is_none_or(|c| !c.is_alphanumeric())
}

fn is_subsequence(text: &str, term: &str) -> bool {
    let mut wanted = term.chars().peekable();
    for c in text.chars() {
        if wanted.peek() == Some(&c) {
            wanted.next();
        }
    }
    wanted.peek().is_none()
}

/// Byte ranges of the leftmost subsequence match, one per char.
fn subsequence(field: &Field, term: &Term) -> Vec<Range<usize>> {
    let mut wanted = term.text.chars().peekable();
    let mut out = Vec::new();
    for (i, c) in field.lower.char_indices() {
        if wanted.peek() == Some(&c) {
            wanted.next();
            out.push(i..i + c.len_utf8());
        }
    }
    out
}

/// Sorts and joins overlapping or touching ranges.
fn merge(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}
