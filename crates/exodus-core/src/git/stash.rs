//! Stash: list, create, apply, pop, drop and view.

use super::diff::FileDiff;
use super::diff_parse::parse_diff_bytes;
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

    /// Applies the stash `hash` keeping it in the list. `index` is where
    /// the caller saw it; see [`locate_stash`](Self::locate_stash).
    pub fn stash_apply(&self, index: usize, hash: &str) -> Result<(), GitError> {
        let at = self.locate_stash(index, hash)?;
        self.run(&["stash", "apply", &reference(at)]).map(|_| ())
    }

    /// Applies the stash `hash` and drops it.
    pub fn stash_pop(&self, index: usize, hash: &str) -> Result<(), GitError> {
        let at = self.locate_stash(index, hash)?;
        self.run(&["stash", "pop", &reference(at)]).map(|_| ())
    }

    /// Deletes the stash `hash`.
    pub fn stash_drop(&self, index: usize, hash: &str) -> Result<(), GitError> {
        let at = self.locate_stash(index, hash)?;
        self.run(&["stash", "drop", &reference(at)]).map(|_| ())
    }

    /// Where the stash `hash` is now. Positions shift when a stash is
    /// pushed or dropped elsewhere (a terminal, another window), so
    /// `stash@{index}` is checked first and the list searched after;
    /// a stash that is gone is [`GitError::Stale`], never another one.
    pub fn locate_stash(&self, index: usize, hash: &str) -> Result<usize, GitError> {
        let out = self.run_raw(&["rev-parse", "--verify", "-q", &reference(index)], None)?;
        if out.success() && out.stdout_string().trim() == hash {
            return Ok(index);
        }
        self.stashes()?
            .into_iter()
            .find(|s| s.hash == hash)
            .map(|s| s.index)
            .ok_or_else(|| GitError::Stale(format!("stash {hash} no longer exists")))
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
        Ok(parse_diff_bytes(&self.run(&args)?.stdout))
    }
}
