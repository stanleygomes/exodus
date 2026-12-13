//! Stash: list, create, apply, pop, drop and view.

use super::diff::{FileDiff, parse_diff};
use super::error::GitError;
use super::repo::Repo;

/// One stash entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StashEntry {
    /// Position (0 is the newest), used by apply, pop, drop and show.
    pub index: usize,
    /// Commit id of the stash.
    pub hash: String,
    /// Unix time of creation.
    pub timestamp: i64,
    /// Message, like `On main: wip`.
    pub message: String,
}

fn parse_stashes(text: &str) -> Vec<StashEntry> {
    text.lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let mut f = line.splitn(3, '\u{1f}');
            let hash = f.next()?.to_string();
            let timestamp = f.next()?.parse().ok()?;
            Some(StashEntry {
                index,
                hash,
                timestamp,
                message: f.next()?.to_string(),
            })
        })
        .collect()
}

fn reference(index: usize) -> String {
    format!("stash@{{{index}}}")
}

impl Repo {
    /// All stashes, newest first.
    pub fn stashes(&self) -> Result<Vec<StashEntry>, GitError> {
        let out = self.run(&["stash", "list", "--format=%H%x1f%ct%x1f%gs"])?;
        Ok(parse_stashes(&out.stdout_string()))
    }

    /// Stashes the work tree and index. Fails with `NothingToDo` when
    /// there is nothing to save.
    pub fn stash_push(
        &self,
        message: Option<&str>,
        include_untracked: bool,
    ) -> Result<(), GitError> {
        let mut args = vec!["stash", "push"];
        if include_untracked {
            args.push("--include-untracked");
        }
        if let Some(m) = message {
            args.extend(["-m", m]);
        }
        let out = self.run(&args)?;
        // Git exits 0 and only prints a notice when there is nothing to save.
        if out.stdout_string().contains("No local changes to save") {
            return Err(GitError::NothingToDo("no local changes to save".into()));
        }
        Ok(())
    }

    /// Applies a stash keeping it in the list.
    pub fn stash_apply(&self, index: usize) -> Result<(), GitError> {
        self.run(&["stash", "apply", &reference(index)]).map(|_| ())
    }

    /// Applies a stash and drops it.
    pub fn stash_pop(&self, index: usize) -> Result<(), GitError> {
        self.run(&["stash", "pop", &reference(index)]).map(|_| ())
    }

    /// Deletes a stash.
    pub fn stash_drop(&self, index: usize) -> Result<(), GitError> {
        self.run(&["stash", "drop", &reference(index)]).map(|_| ())
    }

    /// Diff of a stash, untracked files included.
    pub fn stash_diff(&self, index: usize) -> Result<Vec<FileDiff>, GitError> {
        // `stash show` mangles `--src-prefix` on its untracked part (git
        // 2.53 prints `ludenew` for `b/new`), so the prefixes are pinned
        // through config overrides instead of flags.
        let stash = reference(index);
        let args = [
            "-c",
            "diff.noprefix=false",
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.srcPrefix=a/",
            "-c",
            "diff.dstPrefix=b/",
            "stash",
            "show",
            "-p",
            "--include-untracked",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            &stash,
        ];
        Ok(parse_diff(&self.run(&args)?.stdout_string()))
    }
}
