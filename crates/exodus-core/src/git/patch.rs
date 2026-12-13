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
fn marker(line: &DiffLine, selected: bool, reverse: bool) -> Option<u8> {
    match (line.kind, selected, reverse) {
        (LineKind::Context, _, _) => Some(b' '),
        (LineKind::Added, true, _) => Some(b'+'),
        (LineKind::Removed, true, _) => Some(b'-'),
        // Unselected changes must look "already applied" to git apply:
        (LineKind::Removed, false, false) | (LineKind::Added, false, true) => Some(b' '),
        (LineKind::Added, false, false) | (LineKind::Removed, false, true) => None,
    }
}

/// Refuses files whose parts cannot be patched on their own.
fn check_partial(file: &FileDiff) -> Result<(), GitError> {
    let whole = |what: &str| GitError::WholeFileOnly(format!("{what}: {}", file.path()));
    if file.binary {
        return Err(whole("binary file"));
    }
    match file.state {
        FileState::Renamed | FileState::Copied => Err(whole("renamed file")),
        _ => Ok(()),
    }
}

/// A new or deleted file only goes whole: half of a new file would be
/// staged as "created" with part of its content, and a deletion cannot
/// keep some lines and still delete the file.
fn check_lines(file: &FileDiff, changed: usize, picked: usize) -> Result<(), GitError> {
    let what = match file.state {
        FileState::Added => "new file",
        FileState::Deleted => "deleted file",
        _ => return Ok(()),
    };
    if picked == changed && file.hunks.len() == 1 {
        return Ok(());
    }
    Err(GitError::WholeFileOnly(format!("{what}: {}", file.path())))
}

/// Builds the patch for `hunk` of `file`, with the original bytes of
/// every line (text that is not UTF-8 goes back unchanged).
///
/// `lines` are indexes into `Hunk::lines`; `None` takes the whole hunk.
/// A line that carries a `\ No newline` marker brings it along, so
/// selecting only half of a "newline added at EOF" change is not
/// supported by git itself either. Binary, renamed, new and deleted
/// files fail with [`GitError::WholeFileOnly`] unless the selection is
/// the whole file.
pub fn build_patch(
    file: &FileDiff,
    hunk: usize,
    lines: Option<&[usize]>,
    action: PatchAction,
) -> Result<Vec<u8>, GitError> {
    let invalid = |msg: &str| GitError::InvalidInput(msg.to_string());
    check_partial(file)?;
    let hunk_ref = file
        .hunks
        .get(hunk)
        .ok_or_else(|| invalid("no such hunk"))?;
    let selected = |i: usize| lines.is_none_or(|l| l.contains(&i));
    let changes = || {
        hunk_ref
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind != LineKind::Context)
    };
    let picked = changes().filter(|(i, _)| selected(*i)).count();
    if picked == 0 {
        return Err(invalid("no changed line selected"));
    }
    check_lines(file, changes().count(), picked)?;
    let reverse = action.reverse();
    let mut body = Vec::new();
    let (mut old_len, mut new_len) = (0u32, 0u32);
    for (i, line) in hunk_ref.lines.iter().enumerate() {
        let Some(mark) = marker(line, selected(i), reverse) else {
            continue;
        };
        old_len += u32::from(mark != b'+');
        new_len += u32::from(mark != b'-');
        body.push(mark);
        body.extend_from_slice(line.bytes());
        body.push(b'\n');
        if line.no_newline {
            body.extend_from_slice(b"\\ No newline at end of file\n");
        }
    }
    let start = if reverse {
        hunk_ref.new_start
    } else {
        hunk_ref.old_start
    };
    let mut patch = file.header_bytes();
    patch.push(b'\n');
    patch.extend_from_slice(
        format!(
            "@@ -{start},{old_len} +{start},{new_len} @@ {}\n",
            hunk_ref.section
        )
        .as_bytes(),
    );
    patch.extend_from_slice(&body);
    Ok(patch)
}
