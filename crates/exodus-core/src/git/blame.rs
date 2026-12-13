//! `git blame --porcelain` for one file.

use super::error::GitError;
use super::repo::Repo;

/// Who last touched one line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlameLine {
    /// One-based line number in the final file.
    pub line: u32,
    /// Commit that introduced the line (all zeros when uncommitted).
    pub hash: String,
    /// Author name.
    pub author: String,
    /// Author date as Unix time.
    pub timestamp: i64,
    /// First line of the commit message.
    pub summary: String,
    /// Line content.
    pub text: String,
}

#[derive(Default, Clone)]
struct Meta {
    author: String,
    timestamp: i64,
    summary: String,
}

/// Parses `git blame --porcelain` output.
pub fn parse_blame(text: &str) -> Result<Vec<BlameLine>, GitError> {
    let mut metas: std::collections::HashMap<String, Meta> = Default::default();
    let mut result = Vec::new();
    let mut current: Option<(String, u32)> = None;
    for line in text.split('\n') {
        if let Some(content) = line.strip_prefix('\t') {
            let (hash, number) = current
                .take()
                .ok_or_else(|| GitError::Parse("blame line without header".into()))?;
            let meta = metas.get(&hash).cloned().unwrap_or_default();
            result.push(BlameLine {
                line: number,
                hash,
                author: meta.author,
                timestamp: meta.timestamp,
                summary: meta.summary,
                text: content.to_string(),
            });
            continue;
        }
        let mut words = line.split(' ');
        let first = words.next().unwrap_or("");
        if first.len() == 40 && first.bytes().all(|b| b.is_ascii_hexdigit()) {
            let number = words.nth(1).and_then(|n| n.parse().ok()).unwrap_or(0);
            metas.entry(first.to_string()).or_default();
            current = Some((first.to_string(), number));
        } else if let Some((hash, _)) = &current {
            let meta = metas.entry(hash.clone()).or_default();
            let value = line.split_once(' ').map_or("", |(_, v)| v);
            match first {
                "author" => meta.author = value.to_string(),
                "author-time" => meta.timestamp = value.parse().unwrap_or(0),
                "summary" => meta.summary = value.to_string(),
                _ => {}
            }
        }
    }
    Ok(result)
}

impl Repo {
    /// Blame of the committed (HEAD) version of `path`, line by line.
    pub fn blame(&self, path: &str) -> Result<Vec<BlameLine>, GitError> {
        let out = self.run(&["blame", "--porcelain", "HEAD", "--", path])?;
        parse_blame(&out.stdout_string())
    }
}
