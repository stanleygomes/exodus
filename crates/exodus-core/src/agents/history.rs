//! SQLite history of agent runs (`~/.local/state/exodus/history.db`).
//!
//! One row per run, keyed by `(host, session, tab, started_ms)`, so starting
//! and finishing a run are the same upsert and a lost "start" is harmless.
//!
//! Runs left open by the previous session are closed on open
//! ([`HistoryStore::close_stale`]) but remembered: if the app then finds
//! the same agent still running in that tab ([`HistoryEvent::Resumed`]),
//! the row is reopened and the run goes on in it instead of being split.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::types::{HistoryEvent, Phase, Run, TabKey};

/// Failure of the history store.
#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    /// SQLite refused.
    #[error("history database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// The folder of the database could not be created.
    #[error("history folder: {0}")]
    Io(#[from] std::io::Error),
    /// The writer thread is gone.
    #[error("history writer is closed")]
    WriterClosed,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS runs (
  id INTEGER PRIMARY KEY,
  host TEXT NOT NULL,
  session TEXT NOT NULL,
  tab TEXT NOT NULL,
  app TEXT,
  started_ms INTEGER NOT NULL,
  ended_ms INTEGER,
  state TEXT NOT NULL,
  msg TEXT,
  duration_ms INTEGER,
  cwd TEXT,
  UNIQUE (host, session, tab, started_ms)
);
CREATE INDEX IF NOT EXISTS runs_ended ON runs (ended_ms DESC);
";

const UPSERT: &str = "
INSERT INTO runs (host, session, tab, app, started_ms, ended_ms, state, msg, duration_ms, cwd)
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
ON CONFLICT (host, session, tab, started_ms) DO UPDATE SET
  app = excluded.app, ended_ms = excluded.ended_ms, state = excluded.state,
  msg = excluded.msg, duration_ms = excluded.duration_ms,
  cwd = COALESCE(excluded.cwd, runs.cwd)";

const COLUMNS: &str = "host, session, tab, app, started_ms, ended_ms, state, msg, cwd";

/// Default database path: `$XDG_STATE_HOME/exodus/history.db`, or
/// `~/.local/state/exodus/history.db`. `None` without a home.
pub fn default_history_path() -> Option<PathBuf> {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
            Some(PathBuf::from(home).join(".local/state"))
        })?;
    Some(state.join("exodus/history.db"))
}

/// Connection to the history database.
#[derive(Debug)]
pub struct HistoryStore {
    conn: Connection,
    /// Runs closed by [`HistoryStore::close_stale`], by tab.
    stale: HashMap<TabKey, Run>,
    /// Resumed runs: tab -> (start seen now, start of the reopened row).
    resumed: HashMap<TabKey, (i64, i64)>,
}

impl HistoryStore {
    /// Opens (creating folders, file and tables) the database at `path`.
    pub fn open(path: &Path) -> Result<Self, HistoryError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path)?;
        // WAL lets the UI read while the writer thread writes.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        conn.execute_batch(SCHEMA)?;
        add_cwd_column(&conn)?;
        Ok(Self {
            conn,
            stale: HashMap::new(),
            resumed: HashMap::new(),
        })
    }

    /// Records a batch of events in one transaction.
    pub fn apply(&mut self, events: &[HistoryEvent]) -> Result<(), HistoryError> {
        let Self {
            conn,
            stale,
            resumed,
        } = self;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(UPSERT)?;
            for event in events {
                let run = continued(event, stale, resumed);
                stmt.execute(params![
                    run.key.host,
                    run.key.session,
                    run.key.tab,
                    run.app,
                    run.started_ms,
                    run.ended_ms,
                    run.state.as_str(),
                    run.msg,
                    run.duration_ms(),
                    run.cwd,
                ])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Closes runs left open by the last session (the app only records
    /// while open) and remembers them for [`HistoryEvent::Resumed`].
    /// Returns how many were closed.
    pub fn close_stale(&mut self, now_ms: i64) -> Result<usize, HistoryError> {
        for run in self.running()? {
            self.stale.entry(run.key.clone()).or_insert(run);
        }
        let sql = "UPDATE runs SET ended_ms = ?1, state = 'idle',
                   duration_ms = MAX(?1 - started_ms, 0) WHERE ended_ms IS NULL";
        Ok(self.conn.execute(sql, [now_ms])?)
    }

    /// Runs in progress, newest first.
    pub fn running(&self) -> Result<Vec<Run>, HistoryError> {
        let sql =
            format!("SELECT {COLUMNS} FROM runs WHERE ended_ms IS NULL ORDER BY started_ms DESC");
        self.query(&sql, [])
    }

    /// Finished runs, most recently ended first.
    pub fn recent(&self, limit: usize) -> Result<Vec<Run>, HistoryError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM runs WHERE ended_ms IS NOT NULL
             ORDER BY ended_ms DESC, id DESC LIMIT ?1"
        );
        self.query(&sql, [i64::try_from(limit).unwrap_or(i64::MAX)])
    }

    /// Finished runs of one tab, most recently ended first.
    pub fn recent_for_tab(&self, key: &TabKey, limit: usize) -> Result<Vec<Run>, HistoryError> {
        let sql = format!(
            "SELECT {COLUMNS} FROM runs
             WHERE ended_ms IS NOT NULL AND host = ?1 AND session = ?2 AND tab = ?3
             ORDER BY ended_ms DESC, id DESC LIMIT ?4"
        );
        self.query(
            &sql,
            params![
                key.host,
                key.session,
                key.tab,
                i64::try_from(limit).unwrap_or(i64::MAX)
            ],
        )
    }

    /// Total rows (for tests and diagnostics).
    pub fn count(&self) -> Result<usize, HistoryError> {
        let n: Option<i64> = self
            .conn
            .query_row("SELECT COUNT(*) FROM runs", [], |r| r.get(0))
            .optional()?;
        Ok(usize::try_from(n.unwrap_or(0)).unwrap_or(0))
    }

    fn query(&self, sql: &str, args: impl rusqlite::Params) -> Result<Vec<Run>, HistoryError> {
        let mut stmt = self.conn.prepare_cached(sql)?;
        let rows = stmt.query_map(args, row_to_run)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// The run to write for `event`: a resumed run takes the start of the
/// row the last session left open (same tab, same agent), and so do the
/// later events of that run.
fn continued(
    event: &HistoryEvent,
    stale: &mut HashMap<TabKey, Run>,
    resumed: &mut HashMap<TabKey, (i64, i64)>,
) -> Run {
    let mut run = event.run().clone();
    // Any event of the tab settles it: only its first one may resume.
    let old = stale.remove(&run.key);
    if matches!(event, HistoryEvent::Resumed(_))
        && let Some(old) = old
        && (old.app.is_none() || run.app.is_none() || old.app == run.app)
    {
        resumed.insert(run.key.clone(), (run.started_ms, old.started_ms));
    }
    if let Some(&(seen, old)) = resumed.get(&run.key)
        && seen == run.started_ms
    {
        run.started_ms = old;
        if matches!(event, HistoryEvent::Finished(_)) {
            resumed.remove(&run.key);
        }
    }
    run
}

fn row_to_run(row: &Row<'_>) -> rusqlite::Result<Run> {
    let state: String = row.get(6)?;
    Ok(Run {
        key: TabKey {
            host: row.get(0)?,
            session: row.get(1)?,
            tab: row.get(2)?,
        },
        app: row.get(3)?,
        started_ms: row.get(4)?,
        ended_ms: row.get(5)?,
        state: Phase::parse(&state),
        msg: row.get(7)?,
        cwd: row.get(8)?,
    })
}

/// Databases made before the `cwd` column get it added.
fn add_cwd_column(conn: &Connection) -> Result<(), HistoryError> {
    let mut stmt = conn.prepare("SELECT 1 FROM pragma_table_info('runs') WHERE name = 'cwd'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE runs ADD COLUMN cwd TEXT")?;
    }
    Ok(())
}
