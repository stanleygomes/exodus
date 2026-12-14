//! Fetch, pull and push, plus the ahead/behind state, the one-button
//! [`Repo::sync`] and the rebase/merge git can stop in the middle of.
//!
//! All of them can take seconds: call them through [`Repo::spawn`].

use super::error::GitError;
use super::repo::Repo;

/// Where the current branch stands against its upstream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncState {
    /// Current branch, `None` when detached.
    pub branch: Option<String>,
    /// Upstream like `origin/main`, `None` when never published.
    pub upstream: Option<String>,
    /// Commits to push.
    pub ahead: u32,
    /// Commits to pull.
    pub behind: u32,
}

/// How `pull` integrates remote commits.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PullMode {
    /// `--ff-only`: refuses to create merges.
    #[default]
    FastForwardOnly,
    /// `--rebase`.
    Rebase,
}

/// An operation git stopped in the middle of (on a conflict): the files
/// are resolved one by one, then it is continued or aborted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InProgress {
    /// `rebase` (also what `pull --rebase` leaves behind).
    Rebase,
    /// `merge`.
    Merge,
}

impl Repo {
    /// The rebase or merge waiting for the user, if any.
    pub fn in_progress(&self) -> Result<Option<InProgress>, GitError> {
        let out = self.run(&["rev-parse", "--absolute-git-dir"])?;
        let dir = std::path::PathBuf::from(out.stdout_string().trim_end_matches('\n'));
        if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
            return Ok(Some(InProgress::Rebase));
        }
        Ok(dir.join("MERGE_HEAD").exists().then_some(InProgress::Merge))
    }

    /// Goes on after the conflicts were resolved (no editor: the
    /// runner's `GIT_EDITOR` keeps the messages).
    pub fn continue_in_progress(&self, op: InProgress) -> Result<(), GitError> {
        match op {
            InProgress::Rebase => self.run(&["rebase", "--continue"]),
            InProgress::Merge => self.run(&["commit", "--no-edit"]),
        }
        .map(|_| ())
    }

    /// Gives up and goes back to where it was before.
    pub fn abort_in_progress(&self, op: InProgress) -> Result<(), GitError> {
        match op {
            InProgress::Rebase => self.run(&["rebase", "--abort"]),
            InProgress::Merge => self.run(&["merge", "--abort"]),
        }
        .map(|_| ())
    }

    /// The one sync button: brings the remote commits in under the local
    /// ones (`pull --rebase --autostash`) and pushes. A branch never
    /// published is just published. On a conflict git stops in the middle
    /// ([`InProgress::Rebase`]) and the error comes back.
    pub fn sync(&self) -> Result<(), GitError> {
        if self.sync_state()?.upstream.is_some() {
            self.run(&["pull", "--rebase", "--autostash"])?;
        }
        self.push(None)
    }

    /// Ahead/behind of the current branch (from the last fetch).
    pub fn sync_state(&self) -> Result<SyncState, GitError> {
        let b = self.status()?.branch;
        Ok(SyncState {
            branch: b.head,
            upstream: b.upstream,
            ahead: b.ahead,
            behind: b.behind,
        })
    }

    /// Fetches all remotes and prunes deleted branches.
    pub fn fetch(&self) -> Result<(), GitError> {
        self.run(&["fetch", "--all", "--prune"]).map(|_| ())
    }

    /// Pulls the upstream of the current branch.
    pub fn pull(&self, mode: PullMode) -> Result<(), GitError> {
        let flag = match mode {
            PullMode::FastForwardOnly => "--ff-only",
            PullMode::Rebase => "--rebase",
        };
        self.run(&["pull", flag]).map(|_| ())
    }

    /// Pushes the current branch; publishes it (`--set-upstream`) when it
    /// has no upstream yet. `remote` defaults to `origin`.
    pub fn push(&self, remote: Option<&str>) -> Result<(), GitError> {
        let state = self.sync_state()?;
        if state.upstream.is_some() {
            return self.run(&["push"]).map(|_| ());
        }
        let branch = state
            .branch
            .ok_or_else(|| GitError::InvalidInput("cannot push a detached HEAD".into()))?;
        let remote = remote.unwrap_or("origin");
        self.run(&["push", "--set-upstream", remote, &branch])
            .map(|_| ())
    }
}
