//! Compare two files or two texts that need not be in any repository
//! (`git diff --no-index`), for the side-by-side compare of the editor.
//!
//! Both sides are written to a private temporary folder first, so the
//! caller can compare unsaved text or the clipboard as easily as files
//! on disk; the folder is removed before returning.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::diff::{FileDiff, PLAIN_DIFF};
use super::diff_parse::parse_diff_bytes;
use super::error::{GitError, classify};
use super::runner::GitRunner;

/// One side of a comparison: the name shown for it and its content.
#[derive(Debug, Clone, Copy)]
pub struct CompareSide<'a> {
    /// File name (no folders), used in the diff header.
    pub name: &'a str,
    /// Content.
    pub bytes: &'a [u8],
}

/// The diff from `old` to `new`; `None` when they are equal.
pub fn compare(
    runner: &dyn GitRunner,
    old: CompareSide<'_>,
    new: CompareSide<'_>,
) -> Result<Option<FileDiff>, GitError> {
    let dir = Scratch::new()?;
    let a = dir.write("a", old)?;
    let b = dir.write("b", new)?;
    let (a, b) = (a.to_string_lossy(), b.to_string_lossy());
    let mut args = vec!["diff", "--no-index"];
    args.extend(PLAIN_DIFF);
    args.extend(["--", a.as_ref(), b.as_ref()]);
    let out = runner.run(&dir.0, &args, None)?;
    // `--no-index` exits 1 when the files differ, 0 when equal.
    if out.code > 1 {
        return Err(classify(&args, &out));
    }
    Ok(parse_diff_bytes(&out.stdout).into_iter().next())
}

/// A private temporary folder, removed on drop.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Self, GitError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("exodus-compare-{}-{n}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }

    /// Writes `side` as `<sub>/<name>` and returns that path, relative to
    /// the folder (git runs inside it).
    fn write(&self, sub: &str, side: CompareSide<'_>) -> Result<PathBuf, GitError> {
        let name = safe_name(side.name);
        std::fs::create_dir(self.0.join(sub))?;
        let rel = Path::new(sub).join(name);
        std::fs::write(self.0.join(&rel), side.bytes)?;
        Ok(rel)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Only the last component, never empty, `.` or `..`.
fn safe_name(name: &str) -> String {
    let last = name.rsplit('/').next().unwrap_or_default();
    if last.is_empty() || last == "." || last == ".." {
        "text".to_owned()
    } else {
        last.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{LineKind, LocalRunner};

    fn side<'a>(name: &'a str, text: &'a str) -> CompareSide<'a> {
        CompareSide {
            name,
            bytes: text.as_bytes(),
        }
    }

    #[test]
    fn compara_dois_textos_fora_de_repositorio() {
        let r = LocalRunner::new();
        let d = compare(&r, side("x.txt", "um\ndois\n"), side("x.txt", "um\ntres\n"))
            .unwrap()
            .unwrap();
        let kinds: Vec<LineKind> = d.hunks[0].lines.iter().map(|l| l.kind).collect();
        assert!(kinds.contains(&LineKind::Removed));
        assert!(kinds.contains(&LineKind::Added));
    }

    #[test]
    fn iguais_nao_tem_diff() {
        let r = LocalRunner::new();
        assert!(
            compare(&r, side("a", "igual\n"), side("b", "igual\n"))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn nome_nunca_sai_da_pasta() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name(".."), "text");
        assert_eq!(safe_name(""), "text");
    }
}
