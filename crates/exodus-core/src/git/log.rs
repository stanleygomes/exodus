//! Paginated history with the graph columns for each commit.

use super::error::GitError;
use super::graph::{GraphRow, GraphState};
use super::repo::Repo;

/// One commit of the history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// Full hash.
    pub hash: String,
    /// Parent hashes (two or more for merges).
    pub parents: Vec<String>,
    /// Author name.
    pub author_name: String,
    /// Author e-mail.
    pub author_email: String,
    /// Author date as Unix time.
    pub timestamp: i64,
    /// Branch, tag and HEAD labels pointing here.
    pub refs: Vec<String>,
    /// First line of the message.
    pub subject: String,
}

/// A commit with its graph row, ready to draw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphCommit {
    /// The commit.
    pub commit: Commit,
    /// Columns and segments for this row.
    pub graph: GraphRow,
}

/// Where the next page starts; keep it between calls.
#[derive(Debug, Clone, Default)]
pub struct LogCursor {
    skip: usize,
    graph: GraphState,
    finished: bool,
}

impl LogCursor {
    /// A cursor at the newest commit.
    pub fn new() -> Self {
        Self::default()
    }

    /// True once a page came back shorter than requested.
    pub fn is_finished(&self) -> bool {
        self.finished
    }
}

fn parse_commit(record: &str) -> Option<Commit> {
    let f: Vec<&str> = record.split('\u{1f}').collect();
    let [hash, parents, name, email, time, refs, subject] = f[..] else {
        return None;
    };
    Some(Commit {
        hash: hash.to_string(),
        parents: parents.split_whitespace().map(str::to_string).collect(),
        author_name: name.to_string(),
        author_email: email.to_string(),
        timestamp: time.parse().ok()?,
        refs: refs
            .split(", ")
            .filter(|r| !r.is_empty())
            .map(str::to_string)
            .collect(),
        subject: subject.to_string(),
    })
}

impl Repo {
    /// Next `limit` commits (newest first, topological order) with graph
    /// rows. `all` follows every branch instead of only HEAD; the stash is
    /// left out (its internal "index on …" commits are not history).
    pub fn log_page(
        &self,
        cursor: &mut LogCursor,
        limit: usize,
        all: bool,
    ) -> Result<Vec<GraphCommit>, GitError> {
        if cursor.finished || limit == 0 || !self.has_head()? {
            cursor.finished = true;
            return Ok(Vec::new());
        }
        let skip = format!("--skip={}", cursor.skip);
        let max = format!("--max-count={limit}");
        let mut args = vec![
            "log",
            "-z",
            "--topo-order",
            "--decorate=short",
            "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s",
            &skip,
            &max,
        ];
        if all {
            args.extend(["--exclude=refs/stash", "--all"]);
        }
        let out = self.run(&args)?.stdout_string();
        let mut page = Vec::new();
        for record in out.split('\0').filter(|r| !r.trim().is_empty()) {
            let commit = parse_commit(record.trim_start_matches('\n'))
                .ok_or_else(|| GitError::Parse(format!("log record: {record}")))?;
            let graph = cursor.graph.advance(&commit.hash, &commit.parents);
            page.push(GraphCommit { commit, graph });
        }
        cursor.skip += page.len();
        cursor.finished = page.len() < limit;
        Ok(page)
    }
}
