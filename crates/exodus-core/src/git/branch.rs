//! Local and remote branches: list, create, switch, rename, delete.

use super::error::GitError;
use super::repo::Repo;

/// One branch as listed by `for-each-ref`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Short name (`main`, or `origin/main` for remotes).
    pub name: String,
    /// True for remote-tracking branches.
    pub is_remote: bool,
    /// True for the checked out branch.
    pub is_current: bool,
    /// Commit id the branch points to.
    pub hash: String,
    /// Upstream of a local branch.
    pub upstream: Option<String>,
    /// Commits ahead of the upstream.
    pub ahead: u32,
    /// Commits behind the upstream.
    pub behind: u32,
}

fn track_count(track: &str, word: &str) -> u32 {
    track
        .split(|c: char| !c.is_alphanumeric())
        .collect::<Vec<_>>()
        .windows(2)
        .find(|w| w[0] == word)
        .and_then(|w| w[1].parse().ok())
        .unwrap_or(0)
}

fn parse_branches(text: &str) -> Vec<Branch> {
    let mut list = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\u{1f}').collect();
        let [head, full, short, hash, upstream, track] = f[..] else {
            continue;
        };
        if full.ends_with("/HEAD") {
            continue;
        }
        list.push(Branch {
            name: short.to_string(),
            is_remote: full.starts_with("refs/remotes/"),
            is_current: head == "*",
            hash: hash.to_string(),
            upstream: (!upstream.is_empty()).then(|| upstream.to_string()),
            ahead: track_count(track, "ahead"),
            behind: track_count(track, "behind"),
        });
    }
    list
}

impl Repo {
    /// Local branches first, then remote ones, each group sorted by name.
    pub fn branches(&self) -> Result<Vec<Branch>, GitError> {
        let format = "--format=%(HEAD)%1f%(refname)%1f%(refname:short)%1f%(objectname)%1f\
                      %(upstream:short)%1f%(upstream:track)";
        let out = self.run(&["for-each-ref", format, "refs/heads", "refs/remotes"])?;
        Ok(parse_branches(&out.stdout_string()))
    }

    /// Creates `name` (at `start` or HEAD) and optionally switches to it.
    pub fn create_branch(
        &self,
        name: &str,
        start: Option<&str>,
        switch: bool,
    ) -> Result<(), GitError> {
        let mut args = if switch {
            vec!["switch", "-c", name]
        } else {
            vec!["branch", name]
        };
        args.extend(start);
        self.run(&args).map(|_| ())
    }

    /// Switches to a local branch. Fails with `Conflict` when local
    /// changes would be overwritten.
    pub fn switch_branch(&self, name: &str) -> Result<(), GitError> {
        self.run(&["switch", name]).map(|_| ())
    }

    /// Creates a local branch tracking `remote_branch` (`origin/x`) and
    /// switches to it.
    pub fn switch_remote_branch(&self, remote_branch: &str) -> Result<(), GitError> {
        self.run(&["switch", "--track", remote_branch]).map(|_| ())
    }

    /// Renames a local branch.
    pub fn rename_branch(&self, old: &str, new: &str) -> Result<(), GitError> {
        self.run(&["branch", "-m", old, new]).map(|_| ())
    }

    /// Deletes a local branch. Without `force` an unmerged branch fails
    /// with `NotMerged`.
    pub fn delete_branch(&self, name: &str, force: bool) -> Result<(), GitError> {
        let flag = if force { "-D" } else { "-d" };
        self.run(&["branch", flag, name]).map(|_| ())
    }
}
