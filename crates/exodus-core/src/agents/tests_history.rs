use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("exodus-hist-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn db(&self) -> PathBuf {
        self.0.join("state/history.db")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(tab: &str, start: i64, end: Option<i64>, state: Phase) -> Run {
    Run {
        key: TabKey::new("desktop", "s1", tab),
        app: Some("claude".into()),
        started_ms: start,
        ended_ms: end,
        state,
        msg: Some("fim".into()),
        cwd: Some("/w/proj".into()),
    }
}

#[test]
fn running_recent_and_upsert() {
    let dir = TempDir::new();
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    store
        .apply(&[HistoryEvent::Started(run("a", 100, None, Phase::Working))])
        .unwrap();
    store
        .apply(&[HistoryEvent::Started(run("b", 200, None, Phase::Blocked))])
        .unwrap();
    let running = store.running().unwrap();
    assert_eq!(running.len(), 2);
    assert_eq!(running[0].key.tab, "b");
    assert!(store.recent(10).unwrap().is_empty());

    // Finishing updates the same row.
    store
        .apply(&[HistoryEvent::Finished(run(
            "a",
            100,
            Some(400),
            Phase::Done,
        ))])
        .unwrap();
    assert_eq!(store.count().unwrap(), 2);
    assert_eq!(store.running().unwrap().len(), 1);
    let recent = store.recent(10).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0], run("a", 100, Some(400), Phase::Done));
    assert_eq!(recent[0].duration_ms(), Some(300));
}

#[test]
fn recent_is_ordered_limited_and_per_tab() {
    let dir = TempDir::new();
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    let events: Vec<_> = (0..5)
        .map(|i| {
            let tab = if i % 2 == 0 { "a" } else { "b" };
            HistoryEvent::Finished(run(tab, i * 10, Some(i * 10 + 5), Phase::Done))
        })
        .collect();
    store.apply(&events).unwrap();
    let recent = store.recent(3).unwrap();
    let ends: Vec<_> = recent.iter().map(|r| r.ended_ms.unwrap()).collect();
    assert_eq!(ends, [45, 35, 25]);
    let tab_a = store
        .recent_for_tab(&TabKey::new("desktop", "s1", "a"), 10)
        .unwrap();
    assert_eq!(tab_a.len(), 3);
    assert!(tab_a.iter().all(|r| r.key.tab == "a"));
}

#[test]
fn close_stale_ends_runs_left_open() {
    let dir = TempDir::new();
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    store
        .apply(&[HistoryEvent::Started(run("a", 100, None, Phase::Working))])
        .unwrap();
    assert_eq!(store.close_stale(160).unwrap(), 1);
    assert!(store.running().unwrap().is_empty());
    let r = &store.recent(1).unwrap()[0];
    assert_eq!((r.state, r.duration_ms()), (Phase::Idle, Some(60)));
}

#[test]
fn writer_writes_in_the_background_and_a_second_connection_reads() {
    let dir = TempDir::new();
    let writer = HistoryWriter::spawn(HistoryStore::open(&dir.db()).unwrap()).unwrap();
    let reader = HistoryStore::open(&dir.db()).unwrap();
    let events: Vec<_> = (0..600)
        .map(|i| HistoryEvent::Finished(run("a", i, Some(i + 1), Phase::Done)))
        .collect();
    writer.send(events).unwrap();
    writer.flush().unwrap();
    assert_eq!(reader.count().unwrap(), 600);
    assert_eq!(writer.failures(), 0);
    // Drop flushes what is still queued.
    writer
        .send([HistoryEvent::Started(run("z", 9_999, None, Phase::Working))])
        .unwrap();
    drop(writer);
    assert_eq!(reader.running().unwrap().len(), 1);
}

#[test]
fn tracker_events_land_in_the_history() {
    let dir = TempDir::new();
    let writer = HistoryWriter::spawn(HistoryStore::open(&dir.db()).unwrap()).unwrap();
    let clock = ManualClock::new(1_000);
    let mut tracker = AgentTracker::new(clock.clone());
    let key = TabKey::new("desktop", "s1", "a");
    let report = |state: &str| StatusReport {
        state: state.into(),
        app: Some("claude".into()),
        ..StatusReport::default()
    };
    writer
        .send(tracker.on_status_changed(&key, &report("working")).history)
        .unwrap();
    writer.flush().unwrap();
    let store = HistoryStore::open(&dir.db()).unwrap();
    assert_eq!(store.running().unwrap().len(), 1);
    clock.advance(2_000);
    writer
        .send(tracker.on_status_changed(&key, &report("done")).history)
        .unwrap();
    writer.flush().unwrap();
    assert!(store.running().unwrap().is_empty());
    let r = &store.recent(1).unwrap()[0];
    assert_eq!(
        (r.key.clone(), r.duration_ms(), r.state),
        (key, Some(2_000), Phase::Done)
    );
}

#[test]
fn default_path_ends_with_the_documented_file() {
    if let Some(p) = default_history_path() {
        assert!(p.ends_with("exodus/history.db"));
    }
}

#[test]
fn cwd_goes_with_the_run() {
    let dir = TempDir::new();
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    let clock = ManualClock::new(1_000);
    let mut tracker = AgentTracker::new(clock.clone());
    let key = TabKey::new("desktop", "s1", "a");
    tracker.set_cwd(&key, Some("/w/app"));
    let working = StatusReport {
        state: "working".into(),
        ..StatusReport::default()
    };
    store
        .apply(&tracker.on_status_changed(&key, &working).history)
        .unwrap();
    assert_eq!(store.running().unwrap()[0].cwd.as_deref(), Some("/w/app"));
}

#[test]
fn old_database_gets_the_cwd_column() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.db().parent().unwrap()).unwrap();
    let old = rusqlite::Connection::open(dir.db()).unwrap();
    old.execute_batch(
        "CREATE TABLE runs (id INTEGER PRIMARY KEY, host TEXT NOT NULL,
         session TEXT NOT NULL, tab TEXT NOT NULL, app TEXT,
         started_ms INTEGER NOT NULL, ended_ms INTEGER, state TEXT NOT NULL,
         msg TEXT, duration_ms INTEGER, UNIQUE (host, session, tab, started_ms));
         INSERT INTO runs (host, session, tab, started_ms, ended_ms, state)
         VALUES ('h', 's', 't', 1, 2, 'done');",
    )
    .unwrap();
    drop(old);
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    assert_eq!(store.recent(5).unwrap()[0].cwd, None);
    store
        .apply(&[HistoryEvent::Finished(run("b", 5, Some(9), Phase::Done))])
        .unwrap();
    assert_eq!(store.recent(1).unwrap()[0].cwd.as_deref(), Some("/w/proj"));
    drop(store);
    assert!(HistoryStore::open(&dir.db()).is_ok());
}

#[test]
fn resumed_run_continues_the_row_the_last_session_left_open() {
    let dir = TempDir::new();
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    store
        .apply(&[HistoryEvent::Started(run("a", 100, None, Phase::Working))])
        .unwrap();
    drop(store);
    // The app opens again at 500 and finds the agent still working.
    let writer = HistoryWriter::open(dir.db(), 500).unwrap();
    writer
        .send([HistoryEvent::Resumed(run("a", 500, None, Phase::Working))])
        .unwrap();
    writer.flush().unwrap();
    let reader = HistoryStore::open(&dir.db()).unwrap();
    let running = reader.running().unwrap();
    assert_eq!(running.len(), 1, "reopened, not split");
    assert_eq!(running[0].started_ms, 100);
    writer
        .send([HistoryEvent::Finished(run(
            "a",
            500,
            Some(900),
            Phase::Done,
        ))])
        .unwrap();
    writer.flush().unwrap();
    assert_eq!(reader.count().unwrap(), 1);
    let r = &reader.recent(1).unwrap()[0];
    assert_eq!((r.state, r.started_ms), (Phase::Done, 100));
    assert_eq!(r.duration_ms(), Some(800));
}

#[test]
fn stale_run_of_another_agent_or_never_resumed_stays_closed() {
    let dir = TempDir::new();
    let mut store = HistoryStore::open(&dir.db()).unwrap();
    let mut other = run("a", 100, None, Phase::Working);
    other.app = Some("codex".into());
    store
        .apply(&[
            HistoryEvent::Started(other),
            HistoryEvent::Started(run("b", 100, None, Phase::Working)),
        ])
        .unwrap();
    assert_eq!(store.close_stale(500).unwrap(), 2);
    store
        .apply(&[HistoryEvent::Resumed(run("a", 500, None, Phase::Working))])
        .unwrap();
    let running = store.running().unwrap();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].started_ms, 500, "another agent: a new run");
    assert_eq!(store.count().unwrap(), 3, "tab b stays closed");
}

#[test]
fn writer_that_cannot_open_refuses_events() {
    let dir = TempDir::new();
    std::fs::create_dir_all(dir.db()).unwrap();
    let writer = HistoryWriter::open(dir.db(), 0).unwrap();
    // The thread gave up: sending fails sooner or later.
    let failed = (0..100).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(5));
        writer
            .send([HistoryEvent::Started(run("a", 1, None, Phase::Working))])
            .is_err()
    });
    assert!(failed);
}
