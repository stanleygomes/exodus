//! The notes folder: list, create, rename, delete, search, atomic write.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use super::NoteError;
use super::name::{sanitize, validate_id};

const EXT: &str = "md";
const TRASH: &str = ".trash";
const PREVIEW_CHARS: usize = 80;
/// Bytes read to build a summary: title and preview are in the first
/// lines, so a 2 MB note costs the same as a short one.
const SUMMARY_BYTES: u64 = 8 * 1024;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A note as shown in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSummary {
    /// File name without `.md`; stable key for the other operations.
    pub id: String,
    /// First non-empty line, `#` dropped ([`title_of`]); empty for an
    /// empty note.
    pub title: String,
    /// Last modification time of the file.
    pub modified: SystemTime,
    /// Short excerpt of the first body line.
    pub preview: String,
}

/// Folder of Markdown notes (root injected).
#[derive(Debug, Clone)]
pub struct NoteStore {
    root: PathBuf,
}

impl NoteStore {
    /// Opens the store, creating the folder if needed.
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, NoteError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    /// Path of the file of note `id` (validated, so it cannot escape the root).
    pub fn path(&self, id: &str) -> Result<PathBuf, NoteError> {
        validate_id(id)?;
        Ok(self.root.join(format!("{id}.{EXT}")))
    }

    /// Lists the notes, most recently modified first.
    pub fn list(&self) -> Result<Vec<NoteSummary>, NoteError> {
        let mut notes = Vec::new();
        for entry in fs::read_dir(&self.root)? {
            let path = entry?.path();
            if let Some(summary) = summarize(&path) {
                notes.push(summary);
            }
        }
        notes.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.id.cmp(&b.id)));
        Ok(notes)
    }

    /// Reads the content of a note.
    pub fn read(&self, id: &str) -> Result<String, NoteError> {
        fs::read_to_string(self.path(id)?).map_err(|e| not_found(e, id))
    }

    /// Reads at most the first `limit` bytes of a note (indexing does not
    /// need all of a huge one), cut at a whole UTF-8 character.
    pub fn read_head(&self, id: &str, limit: u64) -> Result<String, NoteError> {
        read_head(&self.path(id)?, limit).map_err(|e| not_found(e, id))
    }

    /// Writes a note atomically (temp file in the same folder, then rename).
    pub fn write(&self, id: &str, content: &str) -> Result<(), NoteError> {
        let path = self.path(id)?;
        atomic_write(&path, content)?;
        Ok(())
    }

    /// Creates a note with a unique, safe name derived from `title`.
    pub fn create(&self, title: &str) -> Result<NoteSummary, NoteError> {
        let stem = sanitize(title)?;
        for n in 1.. {
            let id = if n == 1 {
                stem.clone()
            } else {
                format!("{stem} {n}")
            };
            let heading = format!("# {id}\n\n");
            match create_new(&self.path(&id)?, &heading) {
                Ok(()) => return self.summary(&id),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Err(NoteError::InvalidName(title.to_owned()))
    }

    /// Creates an empty note (the title comes from its first line once
    /// written) named after `stem`, numbered when taken. Returns the id.
    pub fn create_blank(&self, stem: &str) -> Result<String, NoteError> {
        let stem = sanitize(stem)?;
        for n in 1.. {
            let id = if n == 1 {
                stem.clone()
            } else {
                format!("{stem} {n}")
            };
            match create_new(&self.path(&id)?, "") {
                Ok(()) => return Ok(id),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Err(NoteError::InvalidName(stem))
    }

    /// Renames a note: the file follows the title, and a leading `# ` heading
    /// is rewritten. Never overwrites another note. Returns the new id.
    pub fn rename(&self, id: &str, new_title: &str) -> Result<String, NoteError> {
        let new_id = sanitize(new_title)?;
        let old = self.path(id)?;
        let new = self.path(&new_id)?;
        let content = self.read(id)?;
        if new_id != id && new.exists() {
            return Err(NoteError::AlreadyExists(new_id));
        }
        let content = retitle(&content, new_title.trim());
        atomic_write(&old, &content)?;
        if new_id != id {
            // `hard_link` fails if the target exists: no silent overwrite.
            fs::hard_link(&old, &new).map_err(|e| exists_or_io(e, &new_id))?;
            fs::remove_file(&old)?;
        }
        Ok(new_id)
    }

    /// Moves a note to `<root>/.trash/` (a numeric suffix avoids collisions).
    pub fn delete(&self, id: &str) -> Result<(), NoteError> {
        let src = self.path(id)?;
        if !src.is_file() {
            return Err(NoteError::NotFound(id.to_owned()));
        }
        let trash = self.root.join(TRASH);
        fs::create_dir_all(&trash)?;
        for n in 1.. {
            let name = if n == 1 {
                format!("{id}.{EXT}")
            } else {
                format!("{id} ({n}).{EXT}")
            };
            let dst = trash.join(name);
            match fs::hard_link(&src, &dst) {
                Ok(()) => break,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        fs::remove_file(&src)?;
        Ok(())
    }

    /// Notes whose title or content contain every word of `query`
    /// (case-insensitive), title matches first, then by modification.
    pub fn search(&self, query: &str) -> Result<Vec<NoteSummary>, NoteError> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut hits: Vec<(bool, NoteSummary)> = Vec::new();
        for note in self.list()? {
            let title = note.title.to_lowercase();
            let body = self.read(&note.id).unwrap_or_default().to_lowercase();
            let all_title = words.iter().all(|w| title.contains(w));
            let all_any = words.iter().all(|w| title.contains(w) || body.contains(w));
            if all_any {
                hits.push((all_title, note));
            }
        }
        hits.sort_by_key(|(in_title, _)| !*in_title);
        Ok(hits.into_iter().map(|(_, n)| n).collect())
    }

    /// The list entry of one note (reads only the start of the file):
    /// after a save, update that entry instead of listing again.
    pub fn summary(&self, id: &str) -> Result<NoteSummary, NoteError> {
        summarize(&self.path(id)?).ok_or_else(|| NoteError::NotFound(id.to_owned()))
    }
}

/// Atomic file write: temp file next to the target, fsync, rename.
pub(super) fn atomic_write(path: &Path, content: &str) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".tmp-{}-{n}", std::process::id()));
    let result = write_synced(&tmp, content).and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_synced(path: &Path, content: &str) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()
}

fn create_new(path: &Path, content: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(content.as_bytes())
}

fn not_found(e: io::Error, id: &str) -> NoteError {
    if e.kind() == io::ErrorKind::NotFound {
        NoteError::NotFound(id.to_owned())
    } else {
        NoteError::Io(e)
    }
}

fn exists_or_io(e: io::Error, id: &str) -> NoteError {
    if e.kind() == io::ErrorKind::AlreadyExists {
        NoteError::AlreadyExists(id.to_owned())
    } else {
        NoteError::Io(e)
    }
}

fn summarize(path: &Path) -> Option<NoteSummary> {
    let name = path.file_name()?.to_str()?;
    let id = name.strip_suffix(".md")?;
    if id.starts_with('.') || !path.is_file() {
        return None;
    }
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let content = read_head(path, SUMMARY_BYTES).unwrap_or_default();
    let (title, preview) = title_and_preview(&content);
    Some(NoteSummary {
        id: id.to_owned(),
        title,
        modified,
        preview,
    })
}

/// The first `limit` bytes of a file as text, cut at the last whole
/// UTF-8 character (a multi-byte one split by the limit is dropped).
fn read_head(path: &Path, limit: u64) -> io::Result<String> {
    let mut buf = Vec::new();
    fs::File::open(path)?.take(limit).read_to_end(&mut buf)?;
    match String::from_utf8(buf) {
        Ok(text) => Ok(text),
        Err(e) => {
            let (cut, valid) = (
                e.utf8_error().error_len().is_none(),
                e.utf8_error().valid_up_to(),
            );
            let mut bytes = e.into_bytes();
            if cut {
                bytes.truncate(valid);
            }
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
    }
}

/// The title of a note, as Apple Notes does: its first non-empty line,
/// heading marks (`#`) dropped. `None` for an empty note.
#[must_use]
pub fn title_of(content: &str) -> Option<String> {
    content
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| l.trim_start_matches('#').trim())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
}

/// Title ([`title_of`], empty for an empty note: the UI names it) and
/// preview (the next non-empty line).
pub(crate) fn title_and_preview(content: &str) -> (String, String) {
    let title = title_of(content).unwrap_or_default();
    let preview = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .nth(1)
        .unwrap_or_default()
        .chars()
        .take(PREVIEW_CHARS)
        .collect();
    (title, preview)
}

/// Replaces the leading `# ` heading with `title`, if there is one.
fn retitle(content: &str, title: &str) -> String {
    let mut out = String::with_capacity(content.len() + title.len());
    let mut done = false;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim();
        if !done && !trimmed.is_empty() {
            done = true;
            if trimmed.starts_with("# ") {
                let nl = if line.ends_with('\n') { "\n" } else { "" };
                out.push_str(&format!("# {title}{nl}"));
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests;
