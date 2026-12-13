//! `git status --porcelain=v2 --branch -z`, parsed into groups.

use super::error::GitError;
use super::repo::Repo;

/// What happened to a file in one side (index or work tree).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// New file.
    Added,
    /// Content changed.
    Modified,
    /// File removed.
    Deleted,
    /// Moved (see `orig_path`).
    Renamed,
    /// Copied (see `orig_path`).
    Copied,
    /// File type changed (file to symlink...).
    TypeChanged,
    /// Not tracked by git.
    Untracked,
}

/// Why a path is unmerged (the two-letter `XY` code).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictKind {
    /// `DD`: deleted on both sides.
    BothDeleted,
    /// `AU`: added by us.
    AddedByUs,
    /// `UD`: deleted by them.
    DeletedByThem,
    /// `UA`: added by them.
    AddedByThem,
    /// `DU`: deleted by us.
    DeletedByUs,
    /// `AA`: added on both sides.
    BothAdded,
    /// `UU`: modified on both sides.
    BothModified,
}

/// One file in the staged, changes or untracked group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Path relative to the repository root.
    pub path: String,
    /// Previous path for renames and copies.
    pub orig_path: Option<String>,
    /// The kind of change.
    pub kind: ChangeKind,
}

/// One unmerged file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictEntry {
    /// Path relative to the repository root.
    pub path: String,
    /// Which sides did what.
    pub kind: ConflictKind,
}

/// Branch line of the status header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BranchInfo {
    /// Current branch, `None` when detached.
    pub head: Option<String>,
    /// Commit id of HEAD, `None` on a repository without commits.
    pub oid: Option<String>,
    /// Upstream, like `origin/main`.
    pub upstream: Option<String>,
    /// Commits ahead of the upstream.
    pub ahead: u32,
    /// Commits behind the upstream.
    pub behind: u32,
}

/// The whole status, grouped like the Source Control view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// Branch, upstream and ahead/behind.
    pub branch: BranchInfo,
    /// Unmerged files.
    pub conflicts: Vec<ConflictEntry>,
    /// Changes in the index.
    pub staged: Vec<FileChange>,
    /// Changes in the work tree not yet staged.
    pub changes: Vec<FileChange>,
    /// Files git does not know: one by one by default; by folder (`dir/`)
    /// when the user set `status.showUntrackedFiles=normal`.
    pub untracked: Vec<FileChange>,
    /// True when `status.showUntrackedFiles=no` hides untracked files
    /// (the UI says so instead of showing an empty group).
    pub untracked_hidden: bool,
}

impl Status {
    /// True when the index has something to commit.
    pub fn has_staged(&self) -> bool {
        !self.staged.is_empty()
    }
}

fn kind_of(c: char) -> Option<ChangeKind> {
    match c {
        'A' => Some(ChangeKind::Added),
        'M' => Some(ChangeKind::Modified),
        'D' => Some(ChangeKind::Deleted),
        'R' => Some(ChangeKind::Renamed),
        'C' => Some(ChangeKind::Copied),
        'T' => Some(ChangeKind::TypeChanged),
        _ => None,
    }
}

fn conflict_kind(xy: &str) -> Option<ConflictKind> {
    Some(match xy {
        "DD" => ConflictKind::BothDeleted,
        "AU" => ConflictKind::AddedByUs,
        "UD" => ConflictKind::DeletedByThem,
        "UA" => ConflictKind::AddedByThem,
        "DU" => ConflictKind::DeletedByUs,
        "AA" => ConflictKind::BothAdded,
        "UU" => ConflictKind::BothModified,
        _ => return None,
    })
}

fn parse_header(line: &str, branch: &mut BranchInfo) {
    let Some((key, value)) = line.split_once(' ') else {
        return;
    };
    match key {
        "branch.oid" if value != "(initial)" => branch.oid = Some(value.to_string()),
        "branch.head" if value != "(detached)" => branch.head = Some(value.to_string()),
        "branch.upstream" => branch.upstream = Some(value.to_string()),
        "branch.ab" => {
            for part in value.split(' ') {
                let n = part.get(1..).and_then(|s| s.parse().ok()).unwrap_or(0);
                match part.chars().next() {
                    Some('+') => branch.ahead = n,
                    Some('-') => branch.behind = n,
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn push_entry(status: &mut Status, xy: &str, path: &str, orig: Option<&str>) {
    let mut chars = xy.chars();
    let (x, y) = (chars.next().unwrap_or('.'), chars.next().unwrap_or('.'));
    let make = |kind: ChangeKind| FileChange {
        path: path.to_string(),
        orig_path: orig
            .filter(|_| matches!(kind, ChangeKind::Renamed | ChangeKind::Copied))
            .map(str::to_string),
        kind,
    };
    if let Some(kind) = kind_of(x) {
        status.staged.push(make(kind));
    }
    if let Some(kind) = kind_of(y) {
        status.changes.push(make(kind));
    }
}

/// Parses the raw `-z` output of `git status --porcelain=v2 --branch`.
pub fn parse_status(raw: &[u8]) -> Result<Status, GitError> {
    let text = String::from_utf8_lossy(raw);
    let mut status = Status::default();
    let mut tokens = text.split('\0').filter(|t| !t.is_empty());
    while let Some(tok) = tokens.next() {
        let bad = || GitError::Parse(format!("status entry: {tok}"));
        match tok.as_bytes().first() {
            Some(b'#') => parse_header(tok.get(2..).unwrap_or(""), &mut status.branch),
            Some(b'1') => {
                let f: Vec<&str> = tok.splitn(9, ' ').collect();
                let (xy, path) = (f.get(1).ok_or_else(bad)?, f.get(8).ok_or_else(bad)?);
                push_entry(&mut status, xy, path, None);
            }
            Some(b'2') => {
                let f: Vec<&str> = tok.splitn(10, ' ').collect();
                let (xy, path) = (f.get(1).ok_or_else(bad)?, f.get(9).ok_or_else(bad)?);
                let orig = tokens.next();
                push_entry(&mut status, xy, path, orig);
            }
            Some(b'u') => {
                let f: Vec<&str> = tok.splitn(11, ' ').collect();
                let (xy, path) = (f.get(1).ok_or_else(bad)?, f.get(10).ok_or_else(bad)?);
                let kind = conflict_kind(xy).ok_or_else(bad)?;
                status.conflicts.push(ConflictEntry {
                    path: (*path).to_string(),
                    kind,
                });
            }
            Some(b'?') => status.untracked.push(FileChange {
                path: tok.get(2..).unwrap_or("").to_string(),
                orig_path: None,
                kind: ChangeKind::Untracked,
            }),
            _ => {}
        }
    }
    Ok(status)
}

/// How untracked files are listed, from `status.showUntrackedFiles`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Untracked {
    No,
    Normal,
    All,
}

impl Untracked {
    /// Git's reading of the setting; unset means one by one (`all`),
    /// the panel's own default.
    fn from_config(value: Option<&str>) -> Self {
        match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            None | Some("all") => Self::All,
            Some("no" | "false" | "off" | "0") => Self::No,
            Some(_) => Self::Normal,
        }
    }

    const fn flag(self) -> &'static str {
        match self {
            Self::No => "--untracked-files=no",
            Self::Normal => "--untracked-files=normal",
            Self::All => "--untracked-files=all",
        }
    }
}

impl Repo {
    /// Current status: conflicts, staged, changes, untracked, branch.
    ///
    /// Respects the user's `status.showUntrackedFiles` (a huge folder of
    /// build output can be hidden on purpose); when it is unset the files
    /// are listed one by one.
    pub fn status(&self) -> Result<Status, GitError> {
        let config = self.run_raw(&["config", "--get", "status.showUntrackedFiles"], None)?;
        let value = config.success().then(|| config.stdout_string());
        let mode = Untracked::from_config(value.as_deref());
        let args = ["status", "--porcelain=v2", "--branch", "-z", mode.flag()];
        let mut status = parse_status(&self.run(&args)?.stdout)?;
        status.untracked_hidden = mode == Untracked::No;
        Ok(status)
    }
}
