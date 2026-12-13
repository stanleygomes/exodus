//! Side by side view model, built from a parsed [`FileDiff`].

use super::diff::{FileDiff, LineKind};

/// One cell (left or right) of a side by side row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Line number in that file.
    pub number: u32,
    /// Line text.
    pub text: String,
    /// Context, added (right only) or removed (left only).
    pub kind: LineKind,
    /// Index of the line inside `Hunk::lines` (for line selection).
    pub line_index: usize,
}

/// A row of the side by side view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SideRow {
    /// Hunk separator, `hunk` indexes `FileDiff::hunks`.
    Hunk {
        /// Index of the hunk.
        hunk: usize,
        /// The `@@ ... @@` text.
        header: String,
    },
    /// Two cells; either side can be empty (pure add or remove).
    Line {
        /// Index of the hunk.
        hunk: usize,
        /// Old side.
        left: Option<Cell>,
        /// New side.
        right: Option<Cell>,
    },
}

/// The side by side model: rows to draw top to bottom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SideBySide {
    /// Rows in order.
    pub rows: Vec<SideRow>,
}

impl SideBySide {
    /// Pairs removed and added runs index by index; context fills both.
    pub fn from_diff(diff: &FileDiff) -> Self {
        let mut rows = Vec::new();
        for (h, hunk) in diff.hunks.iter().enumerate() {
            rows.push(SideRow::Hunk {
                hunk: h,
                header: format!(
                    "@@ -{},{} +{},{} @@ {}",
                    hunk.old_start, hunk.old_len, hunk.new_start, hunk.new_len, hunk.section
                )
                .trim_end()
                .to_string(),
            });
            let (mut removed, mut added): (Vec<Cell>, Vec<Cell>) = (vec![], vec![]);
            for (i, line) in hunk.lines.iter().enumerate() {
                let number = line.new_no.or(line.old_no).unwrap_or(0);
                let cell = Cell {
                    number,
                    text: line.text.clone(),
                    kind: line.kind,
                    line_index: i,
                };
                match line.kind {
                    LineKind::Removed => removed.push(cell),
                    LineKind::Added => added.push(cell),
                    LineKind::Context => {
                        flush(&mut rows, h, &mut removed, &mut added);
                        let left = Cell {
                            number: line.old_no.unwrap_or(0),
                            ..cell.clone()
                        };
                        rows.push(SideRow::Line {
                            hunk: h,
                            left: Some(left),
                            right: Some(cell),
                        });
                    }
                }
            }
            flush(&mut rows, h, &mut removed, &mut added);
        }
        Self { rows }
    }
}

fn flush(rows: &mut Vec<SideRow>, hunk: usize, removed: &mut Vec<Cell>, added: &mut Vec<Cell>) {
    let (mut left, mut right) = (removed.drain(..), added.drain(..));
    loop {
        let (l, r) = (left.next(), right.next());
        if l.is_none() && r.is_none() {
            break;
        }
        rows.push(SideRow::Line {
            hunk,
            left: l,
            right: r,
        });
    }
}
