//! Parser for `git diff` / `git show` output, from raw bytes.

use std::borrow::Cow;

use super::diff::{DiffLine, FileDiff, FileState, Hunk, LineKind};

/// One output line: lossy text plus the bytes it came from.
struct Line<'a> {
    text: Cow<'a, str>,
    raw: &'a [u8],
}

impl<'a> Line<'a> {
    fn new(raw: &'a [u8]) -> Self {
        Self {
            text: String::from_utf8_lossy(raw),
            raw,
        }
    }

    /// True when `text` is exactly `raw` (valid UTF-8).
    fn exact(&self) -> bool {
        matches!(self.text, Cow::Borrowed(_))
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
fn read_body(hunk: &mut Hunk, lines: &[Line<'_>], pos: &mut usize) {
    let (mut old_left, mut new_left) = (hunk.old_len, hunk.new_len);
    let (mut old_no, mut new_no) = (hunk.old_start, hunk.new_start);
    while let Some(line) = lines.get(*pos) {
        if line.raw.first() == Some(&b'\\') {
            if let Some(last) = hunk.lines.last_mut() {
                last.no_newline = true;
            }
            *pos += 1;
            continue;
        }
        if old_left == 0 && new_left == 0 {
            break;
        }
        let kind = match line.raw.first() {
            Some(b'+') => LineKind::Added,
            Some(b'-') => LineKind::Removed,
            Some(b' ') | None => LineKind::Context,
            _ => break,
        };
        // The marker is ASCII, so byte 1 starts the text in both forms.
        let text = line.text.get(1..).unwrap_or("");
        let raw = (!line.exact()).then(|| line.raw.get(1..).unwrap_or_default().to_vec());
        let has_old = kind != LineKind::Added;
        let has_new = kind != LineKind::Removed;
        hunk.lines.push(DiffLine {
            kind,
            old_no: has_old.then_some(old_no),
            new_no: has_new.then_some(new_no),
            text: text.to_string(),
            raw,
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
    parse_diff_bytes(text.as_bytes())
}

/// Like [`parse_diff`] on raw output: bytes that are not UTF-8 survive in
/// [`DiffLine::raw`] and [`FileDiff::raw_header`].
pub fn parse_diff_bytes(out: &[u8]) -> Vec<FileDiff> {
    let mut lines: Vec<Line<'_>> = out.split(|b| *b == b'\n').map(Line::new).collect();
    if lines.last().is_some_and(|l| l.raw.is_empty()) {
        lines.pop();
    }
    let mut files: Vec<FileDiff> = Vec::new();
    let mut pos = 0;
    while let Some(line) = lines.get(pos) {
        pos += 1;
        if line.text.starts_with("diff --git ") {
            files.push(blank(&line.text));
            push_raw_header(files.last_mut(), line);
        } else if let Some(file) = files.last_mut() {
            if let Some(mut hunk) = parse_hunk_header(&line.text) {
                read_body(&mut hunk, &lines, &mut pos);
                file.hunks.push(hunk);
            } else if file.hunks.is_empty() {
                file.header.push(line.text.to_string());
                push_raw_header(Some(file), line);
                apply_header_line(file, &line.text);
            }
        }
    }
    files
}

/// Keeps the exact header bytes once a header line is not UTF-8 (the
/// lines before it were exact, so their text is their bytes).
fn push_raw_header(file: Option<&mut FileDiff>, line: &Line<'_>) {
    let Some(file) = file else {
        return;
    };
    if file.raw_header.is_none() && !line.exact() {
        let done = file.header.len().saturating_sub(1);
        let before = file.header.iter().take(done).map(|h| h.as_bytes().to_vec());
        file.raw_header = Some(before.collect());
    }
    if let Some(raw) = file.raw_header.as_mut() {
        raw.push(line.raw.to_vec());
    }
}

fn blank(header_line: &str) -> FileDiff {
    let (old, new) = split_git_header(header_line);
    FileDiff {
        old_path: Some(old),
        new_path: Some(new),
        state: FileState::Modified,
        old_mode: None,
        new_mode: None,
        similarity: None,
        binary: false,
        header: vec![header_line.to_string()],
        raw_header: None,
        hunks: Vec::new(),
    }
}
