//! Commit, amend and the 72-column message check.

use super::error::GitError;
use super::repo::Repo;

/// Column limit for commit message lines.
pub const MESSAGE_LIMIT: usize = 72;

/// Number of characters of a line (not bytes), as the counter shows.
pub fn line_length(line: &str) -> usize {
    line.trim_end_matches('\r').chars().count()
}

/// True when the line is within `limit` characters.
pub fn line_fits(line: &str, limit: usize) -> bool {
    line_length(line) <= limit
}

/// Result of checking a whole message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageReport {
    /// Characters in the first line.
    pub subject_len: usize,
    /// Zero-based indexes of the lines over the limit.
    pub too_long: Vec<usize>,
    /// True when the message has no text at all.
    pub empty: bool,
}

impl MessageReport {
    /// True when the message can be committed as is.
    pub fn is_ok(&self) -> bool {
        !self.empty && self.too_long.is_empty()
    }
}

/// Checks every line of `message` against `limit`.
pub fn check_message(message: &str, limit: usize) -> MessageReport {
    let too_long = message
        .lines()
        .enumerate()
        .filter(|(_, l)| !line_fits(l, limit))
        .map(|(i, _)| i)
        .collect();
    MessageReport {
        subject_len: message.lines().next().map_or(0, line_length),
        too_long,
        empty: message.trim().is_empty(),
    }
}

impl Repo {
    /// Commits the index. With `amend` it rewrites the last commit.
    ///
    /// The message goes through stdin and is kept verbatim (`#` lines are
    /// not stripped). Fails with `NothingToDo` when nothing is staged.
    pub fn commit(&self, message: &str, amend: bool) -> Result<(), GitError> {
        if message.trim().is_empty() {
            return Err(GitError::InvalidInput("empty commit message".into()));
        }
        let mut args = vec!["commit", "--cleanup=whitespace", "-F", "-"];
        if amend {
            args.push("--amend");
        }
        self.run_stdin(&args, message.as_bytes()).map(|_| ())
    }

    /// Amends the last commit with the index, keeping its message.
    pub fn amend_no_edit(&self) -> Result<(), GitError> {
        self.run(&["commit", "--amend", "--no-edit"]).map(|_| ())
    }

    /// Message of the last commit (to fill the amend box); `None` when
    /// the repository has no commits.
    pub fn last_message(&self) -> Result<Option<String>, GitError> {
        if !self.has_head()? {
            return Ok(None);
        }
        let out = self.run(&["log", "-1", "--format=%B"])?;
        Ok(Some(out.stdout_string().trim_end().to_string()))
    }
}
