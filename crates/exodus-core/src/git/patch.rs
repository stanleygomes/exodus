//! Builds a valid patch for part of a diff (a hunk or chosen lines).
//!
//! The patch is meant for `git apply`: forward on the index to stage,
//! reversed on the index to unstage, reversed on the work tree to discard.

use super::diff::{DiffLine, FileDiff, FileState, LineKind};
use super::error::GitError;

/// What to do with the selected change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchAction {
    /// Add the selection to the index (diff is index to work tree).
    Stage,
    /// Remove the selection from the index (diff is HEAD to index).
    Unstage,
    /// Throw the selection away from the work tree (diff is index to
    /// work tree).
    Discard,
}

impl PatchAction {
    /// True when the patch is applied with `--reverse`.
    pub fn reverse(self) -> bool {
        self != Self::Stage
    }
}

/// Marker for a line kept as context or emitted as a change.
fn marker(line: &DiffLine, selected: bool, reverse: bool) -> Option<char> {
    match (line.kind, selected, reverse) {
        (LineKind::Context, _, _) => Some(' '),
        (LineKind::Added, true, _) => Some('+'),
        (LineKind::Removed, true, _) => Some('-'),
        // Unselected changes must look "already applied" to git apply:
        (LineKind::Removed, false, false) | (LineKind::Added, false, true) => Some(' '),
        (LineKind::Added, false, false) | (LineKind::Removed, false, true) => None,
    }
}

/// Builds the patch text for `hunk` of `file`.
///
/// `lines` are indexes into `Hunk::lines`; `None` takes the whole hunk.
/// A line that carries a `\ No newline` marker brings it along, so
/// selecting only half of a "newline added at EOF" change is not
/// supported by git itself either.
pub fn build_patch(
    file: &FileDiff,
    hunk: usize,
    lines: Option<&[usize]>,
    action: PatchAction,
) -> Result<String, GitError> {
    let invalid = |msg: &str| GitError::InvalidInput(msg.to_string());
    if file.binary {
        return Err(invalid("binary files can only be staged whole"));
    }
    if matches!(file.state, FileState::Renamed | FileState::Copied) {
        return Err(invalid("renamed files can only be staged whole"));
    }
    let hunk_ref = file
        .hunks
        .get(hunk)
        .ok_or_else(|| invalid("no such hunk"))?;
    let selected = |i: usize| lines.is_none_or(|l| l.contains(&i));
    let any_change = hunk_ref
        .lines
        .iter()
        .enumerate()
        .any(|(i, l)| l.kind != LineKind::Context && selected(i));
    if !any_change {
        return Err(invalid("no changed line selected"));
    }
    let reverse = action.reverse();
    let mut body = String::new();
    let (mut old_len, mut new_len) = (0u32, 0u32);
    for (i, line) in hunk_ref.lines.iter().enumerate() {
        let Some(mark) = marker(line, selected(i), reverse) else {
            continue;
        };
        old_len += u32::from(mark != '+');
        new_len += u32::from(mark != '-');
        body.push(mark);
        body.push_str(&line.text);
        body.push('\n');
        if line.no_newline {
            body.push_str("\\ No newline at end of file\n");
        }
    }
    let start = if reverse {
        hunk_ref.new_start
    } else {
        hunk_ref.old_start
    };
    let mut patch = file.header.join("\n");
    patch.push('\n');
    patch.push_str(&format!(
        "@@ -{start},{old_len} +{start},{new_len} @@ {}\n",
        hunk_ref.section
    ));
    patch.push_str(&body);
    Ok(patch)
}
