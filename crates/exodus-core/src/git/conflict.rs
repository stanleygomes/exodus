//! Merge conflicts: find regions, resolve each one, mark as resolved.

use std::path::Path;

use super::error::GitError;
use super::repo::Repo;
use super::status::ConflictEntry;

/// How to resolve one region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Keep our side (above `=======`).
    Ours,
    /// Keep their side (below `=======`).
    Theirs,
    /// Keep both, ours first.
    Both,
}

/// One `<<<<<<<` ... `>>>>>>>` block. Texts keep their line endings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictRegion {
    /// Our side.
    pub ours: String,
    /// The common ancestor (only with `merge.conflictStyle=diff3`).
    pub base: Option<String>,
    /// Their side.
    pub theirs: String,
    start: String,
    base_marker: Option<String>,
    mid: String,
    end: String,
}

fn label(marker: &str) -> &str {
    marker.get(7..).unwrap_or("").trim()
}

impl ConflictRegion {
    /// Text after `<<<<<<<` (usually `HEAD`).
    pub fn ours_label(&self) -> &str {
        label(&self.start)
    }

    /// Text after `>>>>>>>` (usually the merged branch).
    pub fn theirs_label(&self) -> &str {
        label(&self.end)
    }

    fn render(&self) -> String {
        let mut s = self.start.clone();
        s.push_str(&self.ours);
        if let (Some(m), Some(b)) = (&self.base_marker, &self.base) {
            s.push_str(m);
            s.push_str(b);
        }
        s.push_str(&self.mid);
        s.push_str(&self.theirs);
        s.push_str(&self.end);
        s
    }

    fn resolved(&self, how: Resolution) -> String {
        match how {
            Resolution::Ours => self.ours.clone(),
            Resolution::Theirs => self.theirs.clone(),
            Resolution::Both => {
                let sep = if self.ours.is_empty() || self.ours.ends_with('\n') {
                    ""
                } else {
                    "\n"
                };
                format!("{}{sep}{}", self.ours, self.theirs)
            }
        }
    }
}

/// A piece of a conflicted file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    /// Plain text (also a region already resolved).
    Text(String),
    /// An open conflict.
    Region(ConflictRegion),
}

/// A file split into text and conflict regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictFile {
    /// Segments in file order.
    pub segments: Vec<Segment>,
}

fn is_marker(line: &str, ch: char) -> bool {
    let rest = line.trim_start_matches(ch);
    line.len() - rest.len() == 7 && (rest.is_empty() || rest.starts_with([' ', '\n', '\r']))
}

impl ConflictFile {
    /// Parses text with conflict markers (plain and diff3 styles).
    pub fn parse(text: &str) -> Self {
        let mut segments = Vec::new();
        let mut plain = String::new();
        let mut lines = text.split_inclusive('\n').peekable();
        while let Some(line) = lines.next() {
            if !is_marker(line, '<') {
                plain.push_str(line);
                continue;
            }
            let rest: Vec<&str> = lines.clone().collect();
            match read_region(line, &rest) {
                Some((region, used)) => {
                    if !plain.is_empty() {
                        segments.push(Segment::Text(std::mem::take(&mut plain)));
                    }
                    segments.push(Segment::Region(region));
                    lines.nth(used - 1);
                }
                None => plain.push_str(line),
            }
        }
        if !plain.is_empty() {
            segments.push(Segment::Text(plain));
        }
        Self { segments }
    }

    /// The still open regions, in order.
    pub fn regions(&self) -> Vec<&ConflictRegion> {
        self.segments
            .iter()
            .filter_map(|s| {
                if let Segment::Region(r) = s {
                    Some(r)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Resolves the `index`-th open region (counting open ones only).
    pub fn resolve(&mut self, index: usize, how: Resolution) -> Result<(), GitError> {
        let pos = self
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, Segment::Region(_)))
            .nth(index)
            .map(|(i, _)| i)
            .ok_or_else(|| GitError::InvalidInput(format!("no conflict region {index}")))?;
        if let Segment::Region(r) = &self.segments[pos] {
            self.segments[pos] = Segment::Text(r.resolved(how));
        }
        Ok(())
    }

    /// Resolves every open region the same way.
    pub fn resolve_all(&mut self, how: Resolution) {
        for seg in &mut self.segments {
            if let Segment::Region(r) = seg {
                *seg = Segment::Text(r.resolved(how));
            }
        }
    }

    /// The file content (open regions keep their markers).
    pub fn render(&self) -> String {
        self.segments
            .iter()
            .map(|s| match s {
                Segment::Text(t) => t.clone(),
                Segment::Region(r) => r.render(),
            })
            .collect()
    }
}

/// Reads a region after its `<<<<<<<` line; returns it and the number of
/// following lines used. `None` when the markers never close.
fn read_region(start: &str, rest: &[&str]) -> Option<(ConflictRegion, usize)> {
    let (mut ours, mut theirs, mut base) = (String::new(), String::new(), String::new());
    let (mut base_marker, mut mid) = (None, None);
    for (i, line) in rest.iter().enumerate() {
        let target = if mid.is_some() {
            &mut theirs
        } else if base_marker.is_some() {
            &mut base
        } else {
            &mut ours
        };
        if mid.is_none() && is_marker(line, '|') && base_marker.is_none() {
            base_marker = Some((*line).to_string());
        } else if mid.is_none() && is_marker(line, '=') {
            mid = Some((*line).to_string());
        } else if mid.is_some() && is_marker(line, '>') {
            let region = ConflictRegion {
                ours,
                base: base_marker.is_some().then_some(base),
                theirs,
                start: start.to_string(),
                base_marker,
                mid: mid?,
                end: (*line).to_string(),
            };
            return Some((region, i + 1));
        } else {
            target.push_str(line);
        }
    }
    None
}

fn safe_relative(path: &str) -> Result<&Path, GitError> {
    let p = Path::new(path);
    let bad = p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
    if bad || path.is_empty() {
        return Err(GitError::InvalidInput(format!("bad path: {path}")));
    }
    Ok(p)
}

impl Repo {
    /// Unmerged files (same list as `status().conflicts`).
    pub fn conflicted_files(&self) -> Result<Vec<ConflictEntry>, GitError> {
        Ok(self.status()?.conflicts)
    }

    /// Reads and parses a conflicted file of the work tree.
    pub fn read_conflicts(&self, path: &str) -> Result<ConflictFile, GitError> {
        let bytes = std::fs::read(self.root().join(safe_relative(path)?))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| GitError::InvalidInput(format!("{path} is not UTF-8 text")))?;
        Ok(ConflictFile::parse(&text))
    }

    /// Resolves one region of the file on disk (`index` counts open ones).
    pub fn resolve_region(
        &self,
        path: &str,
        index: usize,
        how: Resolution,
    ) -> Result<(), GitError> {
        let mut file = self.read_conflicts(path)?;
        file.resolve(index, how)?;
        std::fs::write(self.root().join(safe_relative(path)?), file.render())?;
        Ok(())
    }

    /// Stages the file as resolved. Fails with `Conflict` while regions
    /// remain open.
    pub fn mark_resolved(&self, path: &str) -> Result<(), GitError> {
        if !self.read_conflicts(path)?.regions().is_empty() {
            return Err(GitError::Conflict(format!(
                "{path} still has conflict markers"
            )));
        }
        self.stage_paths(&[path])
    }

    /// Takes a whole side for files without markers (add/delete
    /// conflicts), then marks it resolved. `ours = false` takes theirs.
    pub fn resolve_whole_file(&self, path: &str, ours: bool) -> Result<(), GitError> {
        let side = if ours { "--ours" } else { "--theirs" };
        self.run(&["checkout", side, "--", path])?;
        self.stage_paths(&[path])
    }

    /// Resolves a delete/modify conflict by deleting the file.
    pub fn resolve_by_removing(&self, path: &str) -> Result<(), GitError> {
        self.run(&["rm", "-q", "--", path]).map(|_| ())
    }
}
