//! Unified diff model: files, hunks, lines (the parser is in
//! `diff_parse`).
//!
//! Diffs are parsed from raw bytes. Text that is not UTF-8 (a Latin-1
//! file, say) is shown lossily in `text`, and the original bytes are kept
//! next to it so a partial stage writes back exactly what was there.

use super::diff_parse::parse_diff_bytes;
use super::error::GitError;
use super::repo::Repo;

pub use super::diff_parse::parse_diff;

/// How a file differs overall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// Content or mode changed.
    Modified,
    /// New file.
    Added,
    /// Removed file.
    Deleted,
    /// Moved, possibly with edits.
    Renamed,
    /// Copied, possibly with edits.
    Copied,
}

/// Role of one diff line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Unchanged context.
    Context,
    /// Present only in the new version.
    Added,
    /// Present only in the old version.
    Removed,
}

/// One line of a hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// Context, added or removed.
    pub kind: LineKind,
    /// Line number in the old file (not for added lines).
    pub old_no: Option<u32>,
    /// Line number in the new file (not for removed lines).
    pub new_no: Option<u32>,
    /// Text without the leading marker and the newline (lossy UTF-8).
    pub text: String,
    /// The original bytes, only when they are not valid UTF-8 (then
    /// `text` is a lossy copy for display).
    pub raw: Option<Vec<u8>>,
    /// True when followed by `\ No newline at end of file`.
    pub no_newline: bool,
}

impl DiffLine {
    /// The exact bytes of the line, without marker and newline.
    pub fn bytes(&self) -> &[u8] {
        self.raw.as_deref().unwrap_or(self.text.as_bytes())
    }
}

/// A `@@ -a,b +c,d @@` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hunk {
    /// First old line.
    pub old_start: u32,
    /// Old line count.
    pub old_len: u32,
    /// First new line.
    pub new_start: u32,
    /// New line count.
    pub new_len: u32,
    /// Text after the second `@@` (usually the enclosing function).
    pub section: String,
    /// The lines.
    pub lines: Vec<DiffLine>,
}

/// The diff of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// Old path (`None` for added files).
    pub old_path: Option<String>,
    /// New path (`None` for deleted files).
    pub new_path: Option<String>,
    /// Overall state.
    pub state: FileState,
    /// Old mode when it changed or the file was removed.
    pub old_mode: Option<String>,
    /// New mode when it changed or the file was created.
    pub new_mode: Option<String>,
    /// Similarity percentage for renames and copies.
    pub similarity: Option<u8>,
    /// True for binary files (no hunks).
    pub binary: bool,
    /// Header lines, from `diff --git` up to the first hunk (lossy UTF-8).
    pub header: Vec<String>,
    /// The exact header lines, only when some are not valid UTF-8.
    pub raw_header: Option<Vec<Vec<u8>>>,
    /// The hunks.
    pub hunks: Vec<Hunk>,
}

impl FileDiff {
    /// The path to show: the new one, or the old for deleted files.
    pub fn path(&self) -> &str {
        self.new_path
            .as_deref()
            .or(self.old_path.as_deref())
            .unwrap_or("")
    }

    /// The exact header bytes, lines joined by `\n` (no trailing one).
    pub fn header_bytes(&self) -> Vec<u8> {
        match &self.raw_header {
            Some(raw) => raw.join(&b'\n'),
            None => self.header.join("\n").into_bytes(),
        }
    }
}

/// Flags that pin the diff format against the user's config: fixed
/// `a/` `b/` prefixes (beats `diff.noprefix`, `diff.mnemonicPrefix`,
/// `diff.srcPrefix`), raw content (no textconv) and no external tool or
/// color. Patches built from this output apply to the right file.
pub(super) const PLAIN_DIFF: [&str; 5] = [
    "--no-color",
    "--no-ext-diff",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

impl Repo {
    /// Unstaged changes (index to work tree), optionally for one path.
    pub fn diff_unstaged(&self, path: Option<&str>) -> Result<Vec<FileDiff>, GitError> {
        self.diff_with(&["diff"], path)
    }

    /// Staged changes (HEAD to index), optionally for one path.
    pub fn diff_staged(&self, path: Option<&str>) -> Result<Vec<FileDiff>, GitError> {
        self.diff_with(&["diff", "--cached"], path)
    }

    /// The whole content of an untracked file as an "added" diff.
    pub fn diff_untracked(&self, path: &str) -> Result<Option<FileDiff>, GitError> {
        let mut args = vec!["diff", "--no-index"];
        args.extend(PLAIN_DIFF);
        args.extend(["--", "/dev/null", path]);
        let out = self.run_raw(&args, None)?;
        // `--no-index` exits 1 when the files differ.
        if out.code > 1 {
            return Err(super::error::classify(&args, &out));
        }
        Ok(parse_diff_bytes(&out.stdout).into_iter().next())
    }

    /// Files and diff of one commit (merges show the first-parent diff).
    pub fn show_commit(&self, rev: &str) -> Result<Vec<FileDiff>, GitError> {
        let mut args = vec!["show"];
        args.extend(PLAIN_DIFF);
        args.extend(["-M", "--format=", rev]);
        Ok(parse_diff_bytes(&self.run(&args)?.stdout))
    }

    fn diff_with(&self, base: &[&str], path: Option<&str>) -> Result<Vec<FileDiff>, GitError> {
        let mut args = base.to_vec();
        args.extend(PLAIN_DIFF);
        args.push("-M");
        if let Some(p) = path {
            args.extend(["--", p]);
        }
        Ok(parse_diff_bytes(&self.run(&args)?.stdout))
    }
}
