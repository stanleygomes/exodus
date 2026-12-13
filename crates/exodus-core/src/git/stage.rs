//! Stage, unstage and discard: by file, by hunk and by selected lines.

use super::diff::FileDiff;
use super::error::GitError;
use super::patch::{PatchAction, build_patch};
use super::repo::Repo;
use super::status::{ChangeKind, FileChange};

impl Repo {
    /// Applies `action` to a hunk (`lines = None`) or to the chosen lines
    /// of it. `file` must come from the matching diff (unstaged for
    /// stage and discard, staged for unstage), parsed from the current
    /// state of the repository.
    pub fn apply_selection(
        &self,
        file: &FileDiff,
        hunk: usize,
        lines: Option<&[usize]>,
        action: PatchAction,
    ) -> Result<(), GitError> {
        let patch = build_patch(file, hunk, lines, action)?;
        let args: &[&str] = match action {
            PatchAction::Stage => &["apply", "--cached", "--whitespace=nowarn", "-"],
            PatchAction::Unstage => &["apply", "--cached", "--reverse", "--whitespace=nowarn", "-"],
            PatchAction::Discard => &["apply", "--reverse", "--whitespace=nowarn", "-"],
        };
        self.run_stdin(args, &patch).map(|_| ())
    }

    /// `git add` for the given paths (any number: they go on stdin, so a
    /// group of 20 000 files does not hit the argument size limit).
    pub fn stage_paths(&self, paths: &[&str]) -> Result<(), GitError> {
        self.run_with_paths(&["add", "--all"], paths)
    }

    /// Stages everything, including untracked files.
    pub fn stage_all(&self) -> Result<(), GitError> {
        self.run(&["add", "--all"]).map(|_| ())
    }

    /// Takes the paths out of the index (works before the first commit).
    pub fn unstage_paths(&self, paths: &[&str]) -> Result<(), GitError> {
        if self.has_head()? {
            self.run_with_paths(&["restore", "--staged"], paths)
        } else {
            self.run_with_paths(&["rm", "--cached", "-r", "-q"], paths)
        }
    }

    /// Unstages everything.
    pub fn unstage_all(&self) -> Result<(), GitError> {
        self.unstage_paths(&["."])
    }

    /// Discards the work tree change of one file: restores it from the
    /// index, or deletes it when untracked.
    pub fn discard_file(&self, change: &FileChange) -> Result<(), GitError> {
        let path = change.path.as_str();
        if change.kind == ChangeKind::Untracked {
            // A folder shows up as `dir/` when untracked files are not
            // listed one by one (`status.showUntrackedFiles=normal`).
            let mut args = vec!["clean", "-f", "-q"];
            if path.ends_with('/') {
                args.push("-d");
            }
            args.extend(["--", path]);
            self.run(&args).map(|_| ())
        } else {
            self.run(&["restore", "--worktree", "--", path]).map(|_| ())
        }
    }

    /// True when HEAD points to a commit.
    pub fn has_head(&self) -> Result<bool, GitError> {
        Ok(self
            .run_raw(&["rev-parse", "--verify", "-q", "HEAD"], None)?
            .success())
    }

    /// Runs `base` with `paths` fed NUL-separated on stdin (literal, as
    /// every pathspec of the runner).
    fn run_with_paths(&self, base: &[&str], paths: &[&str]) -> Result<(), GitError> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut args = base.to_vec();
        args.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let mut list = Vec::with_capacity(paths.iter().map(|p| p.len() + 1).sum());
        for path in paths {
            list.extend_from_slice(path.as_bytes());
            list.push(0);
        }
        self.run_stdin(&args, &list).map(|_| ())
    }
}
