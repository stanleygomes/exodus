//! The title an agent gave its conversation, for agents that keep it in a
//! file instead of setting the terminal title (OSC 0/2). Claude Code sets
//! the terminal title, so it needs nothing here.
//!
//! Antigravity CLI (`agy`): every running process holds
//! `~/.gemini/antigravity-cli/presence/<conversation id>.lock` open, and
//! `conversation_summaries.db` (SQLite) maps that id to a title the model
//! wrote ("S3 Sandbox Migration Testing"). A fresh `agy` with no message
//! yet holds no lock and has no title. Only this machine: the files of a
//! remote host are not readable from here.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, OptionalExtension};

/// The folder where Antigravity CLI keeps its state, under `home`.
#[must_use]
pub fn antigravity_dir(home: &Path) -> PathBuf {
    home.join(".gemini").join("antigravity-cli")
}

/// Is `name` the Antigravity CLI process?
#[must_use]
pub fn is_antigravity(name: &str) -> bool {
    name == "agy"
}

/// The conversation id in an open file path, if it is a presence lock
/// (`…/presence/<id>.lock`).
#[must_use]
pub fn conversation_of(path: &Path) -> Option<String> {
    let parent = path.parent()?;
    if parent.file_name()? != "presence" {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    let id = name.strip_suffix(".lock")?;
    (!id.is_empty()).then(|| id.to_owned())
}

/// The conversation the process `pid` holds open, read from
/// `/proc/<pid>/fd`.
#[must_use]
pub fn conversation_of_pid(pid: u32) -> Option<String> {
    let fds = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    fds.filter_map(Result::ok)
        .filter_map(|fd| std::fs::read_link(fd.path()).ok())
        .find_map(|target| conversation_of(&target))
}

/// The title of conversation `id` in `dir` (read-only; empty = none).
#[must_use]
pub fn title_of(dir: &Path, id: &str) -> Option<String> {
    let db = dir.join("conversation_summaries.db");
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db, flags).ok()?;
    let title: Option<String> = conn
        .query_row(
            "SELECT title FROM conversation_summaries WHERE conversation_id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()
        .ok()
        .flatten();
    title.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// The conversation title of the Antigravity process `pid`, if any.
#[must_use]
pub fn antigravity_title(home: &Path, pid: u32) -> Option<String> {
    let id = conversation_of_pid(pid)?;
    title_of(&antigravity_dir(home), &id)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn presence_lock_names_the_conversation() {
        let lock = Path::new("/h/.gemini/antigravity-cli/presence/254880d7-38.lock");
        assert_eq!(conversation_of(lock).as_deref(), Some("254880d7-38"));
        let log = Path::new("/h/.gemini/antigravity-cli/log/cli-1.log");
        assert_eq!(conversation_of(log), None);
        assert_eq!(conversation_of(Path::new("/h/presence/.lock")), None);
    }

    #[test]
    fn title_comes_from_the_summaries_db() {
        let dir = tempfile::tempdir().unwrap();
        let conn = Connection::open(dir.path().join("conversation_summaries.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (conversation_id TEXT, title TEXT);
             INSERT INTO conversation_summaries VALUES ('a', 'S3 Sandbox Migration');
             INSERT INTO conversation_summaries VALUES ('b', '  ');",
        )
        .unwrap();
        assert_eq!(
            title_of(dir.path(), "a").as_deref(),
            Some("S3 Sandbox Migration")
        );
        assert_eq!(title_of(dir.path(), "b"), None);
        assert_eq!(title_of(dir.path(), "c"), None);
        assert_eq!(title_of(&dir.path().join("nada"), "a"), None);
    }

    #[test]
    fn own_process_holds_no_presence_lock() {
        assert_eq!(conversation_of_pid(std::process::id()), None);
    }
}
