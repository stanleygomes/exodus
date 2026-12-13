//! Fetch, pull and push, plus the ahead/behind state.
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

impl Repo {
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
