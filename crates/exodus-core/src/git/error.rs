//! Typed errors for the git engine.

use super::runner::GitOutput;

/// Everything that can go wrong when driving the `git` CLI.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    /// The folder is missing or is not inside a git repository.
    #[error("not a git repository: {0}")]
    NotARepository(String),
    /// The `git` executable is not installed (or not in `PATH`).
    #[error("git executable not found in PATH")]
    GitMissing,
    /// A merge, pull, stash apply or checkout stopped on conflicts.
    #[error("conflict: {0}")]
    Conflict(String),
    /// The remote refused a push (non fast-forward, hook declined...).
    #[error("rejected by remote: {0}")]
    Rejected(String),
    /// The remote asked for credentials that could not be provided.
    #[error("authentication failed: {0}")]
    Auth(String),
    /// A fast-forward only pull found diverged branches.
    #[error("branches diverged, cannot fast-forward: {0}")]
    Diverged(String),
    /// Deleting a branch that has commits not merged anywhere else.
    #[error("branch not fully merged: {0}")]
    NotMerged(String),
    /// Nothing staged to commit, nothing to stash, and similar.
    #[error("nothing to do: {0}")]
    NothingToDo(String),
    /// The caller passed something that cannot be turned into a command.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// A part of this file cannot be staged, unstaged or discarded alone
    /// (binary, renamed, new or deleted): act on the whole file.
    #[error("only the whole file can be changed: {0}")]
    WholeFileOnly(String),
    /// The repository changed since the caller read it (for example the
    /// stash list moved), so the action was not taken.
    #[error("the repository changed, nothing was done: {0}")]
    Stale(String),
    /// Git printed something the parsers did not expect.
    #[error("unexpected git output: {0}")]
    Parse(String),
    /// Any other non-zero exit.
    #[error("git {command} failed (exit {code}): {stderr}")]
    Failed {
        /// The git subcommand (first argument).
        command: String,
        /// The exit code.
        code: i32,
        /// What git wrote to stderr (or stdout when stderr was empty).
        stderr: String,
    },
    /// Spawning the process or talking to it failed.
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

const AUTH: &[&str] = &[
    "authentication failed",
    "permission denied (publickey",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "invalid username or password",
];
const REJECTED: &[&str] = &["[rejected]", "[remote rejected]", "non-fast-forward"];
const NOTHING: &[&str] = &[
    "nothing to commit",
    "no changes added to commit",
    "nothing added to commit",
    "no local changes to save",
];
const CONFLICT: &[&str] = &[
    "conflict",
    "automatic merge failed",
    "would be overwritten",
    "needs merge",
    "you have unmerged paths",
];

fn any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| text.contains(n))
}

/// Maps a failed git invocation to the most specific error.
pub fn classify(args: &[&str], out: &GitOutput) -> GitError {
    let stderr = out.stderr.trim().to_string();
    let text = format!("{}\n{}", out.stdout_string(), stderr);
    let low = text.to_lowercase();
    let detail = if stderr.is_empty() {
        text.trim().to_string()
    } else {
        stderr
    };
    if low.contains("not a git repository") {
        GitError::NotARepository(detail)
    } else if any(&low, AUTH) {
        GitError::Auth(detail)
    } else if any(&low, REJECTED) {
        GitError::Rejected(detail)
    } else if low.contains("not fully merged") {
        GitError::NotMerged(detail)
    } else if any(&low, NOTHING) {
        GitError::NothingToDo(detail)
    } else if low.contains("not possible to fast-forward") || low.contains("divergent") {
        GitError::Diverged(detail)
    } else if any(&low, CONFLICT) {
        GitError::Conflict(detail)
    } else {
        let command = args.first().copied().unwrap_or("").to_string();
        GitError::Failed {
            command,
            code: out.code,
            stderr: detail,
        }
    }
}
