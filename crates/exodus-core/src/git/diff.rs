//! Unified diff model and parser: files, hunks, lines.

use super::error::GitError;
use super::repo::Repo;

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
    /// Text without the leading marker and the newline.
    pub text: String,
    /// True when followed by `\ No newline at end of file`.
    pub no_newline: bool,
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
    /// Raw header lines, from `diff --git` up to the first hunk.
    pub header: Vec<String>,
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

    fn blank(header_line: &str) -> Self {
        let (old, new) = split_git_header(header_line);
        Self {
            old_path: Some(old),
            new_path: Some(new),
            state: FileState::Modified,
            old_mode: None,
            new_mode: None,
            similarity: None,
            binary: false,
            header: vec![header_line.to_string()],
            hunks: Vec::new(),
        }
    }
}

/// Splits `diff --git a/P b/P'` (paths may hold spaces) into the two paths.
fn split_git_header(line: &str) -> (String, String) {
    let rest = line.strip_prefix("diff --git ").unwrap_or(line);
    let len = rest.len();
    // Same path on both sides: "a/P b/P" has length 2*|P| + 5.
    if len >= 5 && (len - 5).is_multiple_of(2) {
        let half = (len - 5) / 2;
        let (left, right) = (rest.get(..half + 2), rest.get(half + 3..));
        if let (Some(l), Some(r)) = (left, right)
            && l.get(2..) == r.get(2..)
        {
            return (
                l.get(2..).unwrap_or("").to_string(),
                r.get(2..).unwrap_or("").to_string(),
            );
        }
    }
    match rest.split_once(" b/") {
        Some((l, r)) => (l.trim_start_matches("a/").to_string(), r.to_string()),
        None => (rest.to_string(), rest.to_string()),
    }
}

/// Undoes git's C-style quoting of unusual paths.
fn unquote(raw: &str) -> String {
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return raw.to_string();
    };
    let mut bytes = Vec::new();
    let src = inner.as_bytes();
    let mut i = 0;
    while i < src.len() {
        if src[i] != b'\\' || i + 1 >= src.len() {
            bytes.push(src[i]);
            i += 1;
            continue;
        }
        i += 1;
        match src[i] {
            b'n' => bytes.push(b'\n'),
            b't' => bytes.push(b'\t'),
            b'0'..=b'7' => {
                let end = (i + 3).min(src.len());
                let oct = std::str::from_utf8(&src[i..end]).unwrap_or("0");
                bytes.push(u8::from_str_radix(oct, 8).unwrap_or(b'?'));
                i = end - 1;
            }
            other => bytes.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn side_path(raw: &str, prefix: &str) -> Option<String> {
    let raw = raw.trim_end_matches('\t');
    if raw == "/dev/null" {
        return None;
    }
    let path = unquote(raw);
    Some(
        path.strip_prefix(prefix)
            .map_or(path.clone(), str::to_string),
    )
}

fn apply_header_line(file: &mut FileDiff, line: &str) {
    let rest = |p: &str| line.strip_prefix(p).map(str::to_string);
    if let Some(v) = rest("old mode ") {
        file.old_mode = Some(v);
    } else if let Some(v) = rest("new mode ") {
        file.new_mode = Some(v);
    } else if let Some(v) = rest("new file mode ") {
        (file.state, file.new_mode) = (FileState::Added, Some(v));
    } else if let Some(v) = rest("deleted file mode ") {
        (file.state, file.old_mode) = (FileState::Deleted, Some(v));
    } else if let Some(v) = rest("similarity index ") {
        file.similarity = v.trim_end_matches('%').parse().ok();
    } else if let Some(v) = rest("rename from ").or_else(|| rest("copy from ")) {
        file.old_path = Some(unquote(&v));
        file.state = if line.starts_with("copy") {
            FileState::Copied
        } else {
            FileState::Renamed
        };
    } else if let Some(v) = rest("rename to ").or_else(|| rest("copy to ")) {
        file.new_path = Some(unquote(&v));
    } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
        file.binary = true;
    } else if let Some(v) = rest("--- ") {
        file.old_path = side_path(&v, "a/");
    } else if let Some(v) = rest("+++ ") {
        file.new_path = side_path(&v, "b/");
    }
}

fn parse_range(spec: &str, sign: char) -> Option<(u32, u32)> {
    let body = spec.strip_prefix(sign)?;
    match body.split_once(',') {
        Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
        None => Some((body.parse().ok()?, 1)),
    }
}

fn parse_hunk_header(line: &str) -> Option<Hunk> {
    let rest = line.strip_prefix("@@ ")?;
    let (ranges, section) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(' ')?;
    let (old_start, old_len) = parse_range(old, '-')?;
    let (new_start, new_len) = parse_range(new, '+')?;
    Some(Hunk {
        old_start,
        old_len,
        new_start,
        new_len,
        section: section.trim_start().to_string(),
        lines: Vec::new(),
    })
}

/// Reads hunk body lines starting at `lines[*pos]`.
fn read_body(hunk: &mut Hunk, lines: &[&str], pos: &mut usize) {
    let (mut old_left, mut new_left) = (hunk.old_len, hunk.new_len);
    let (mut old_no, mut new_no) = (hunk.old_start, hunk.new_start);
    while let Some(line) = lines.get(*pos) {
        if line.starts_with('\\') {
            if let Some(last) = hunk.lines.last_mut() {
                last.no_newline = true;
            }
            *pos += 1;
            continue;
        }
        if old_left == 0 && new_left == 0 {
            break;
        }
        let (kind, text) = match line.as_bytes().first() {
            Some(b'+') => (LineKind::Added, &line[1..]),
            Some(b'-') => (LineKind::Removed, &line[1..]),
            Some(b' ') => (LineKind::Context, &line[1..]),
            None => (LineKind::Context, ""),
            _ => break,
        };
        let has_old = kind != LineKind::Added;
        let has_new = kind != LineKind::Removed;
        hunk.lines.push(DiffLine {
            kind,
            old_no: has_old.then_some(old_no),
            new_no: has_new.then_some(new_no),
            text: text.to_string(),
            no_newline: false,
        });
        if has_old {
            old_no += 1;
            old_left = old_left.saturating_sub(1);
        }
        if has_new {
            new_no += 1;
            new_left = new_left.saturating_sub(1);
        }
        *pos += 1;
    }
}

/// Parses `git diff` / `git show` output into per-file diffs.
pub fn parse_diff(text: &str) -> Vec<FileDiff> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    let mut files: Vec<FileDiff> = Vec::new();
    let mut pos = 0;
    while let Some(line) = lines.get(pos).copied() {
        pos += 1;
        if line.starts_with("diff --git ") {
            files.push(FileDiff::blank(line));
        } else if let Some(file) = files.last_mut() {
            if let Some(mut hunk) = parse_hunk_header(line) {
                read_body(&mut hunk, &lines, &mut pos);
                file.hunks.push(hunk);
            } else if file.hunks.is_empty() {
                file.header.push(line.to_string());
                apply_header_line(file, line);
            }
        }
    }
    files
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
        Ok(parse_diff(&out.stdout_string()).into_iter().next())
    }

    /// Files and diff of one commit (merges show the first-parent diff).
    pub fn show_commit(&self, rev: &str) -> Result<Vec<FileDiff>, GitError> {
        let mut args = vec!["show"];
        args.extend(PLAIN_DIFF);
        args.extend(["-M", "--format=", rev]);
        Ok(parse_diff(&self.run(&args)?.stdout_string()))
    }

    fn diff_with(&self, base: &[&str], path: Option<&str>) -> Result<Vec<FileDiff>, GitError> {
        let mut args = base.to_vec();
        args.extend(PLAIN_DIFF);
        args.push("-M");
        if let Some(p) = path {
            args.extend(["--", p]);
        }
        Ok(parse_diff(&self.run(&args)?.stdout_string()))
    }
}
