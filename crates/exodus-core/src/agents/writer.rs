//! Background writer: events go through a channel to one thread that writes
//! them to SQLite in batches, so the UI thread never waits on the disk.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use super::history::{HistoryError, HistoryStore};
use super::types::HistoryEvent;

/// Largest batch written in one transaction.
const MAX_BATCH: usize = 256;

enum Msg {
    Event(HistoryEvent),
    /// Replies once everything sent before it is on disk.
    Flush(Sender<()>),
}

/// Handle to the writer thread. Dropping it flushes and stops the thread.
#[derive(Debug)]
pub struct HistoryWriter {
    tx: Option<Sender<Msg>>,
    handle: Option<JoinHandle<()>>,
    failures: Arc<AtomicU64>,
}

impl HistoryWriter {
    /// Moves `store` to a new thread.
    pub fn spawn(store: HistoryStore) -> Result<Self, HistoryError> {
        Self::spawn_with(move || Ok(store))
    }

    /// Opens the database at `path` on the writer thread (the caller never
    /// waits on the disk) and closes the runs the last session left open
    /// ([`HistoryStore::close_stale`] at `now_ms`). If it cannot be opened
    /// the thread ends and [`HistoryWriter::send`] fails from then on.
    pub fn open(path: PathBuf, now_ms: i64) -> Result<Self, HistoryError> {
        Self::spawn_with(move || {
            let mut store = HistoryStore::open(&path)?;
            store.close_stale(now_ms)?;
            Ok(store)
        })
    }

    fn spawn_with<F>(make: F) -> Result<Self, HistoryError>
    where
        F: FnOnce() -> Result<HistoryStore, HistoryError> + Send + 'static,
    {
        let (tx, rx) = channel::<Msg>();
        let failures = Arc::new(AtomicU64::new(0));
        let failed = Arc::clone(&failures);
        let handle = std::thread::Builder::new()
            .name("exodus-history".into())
            .spawn(move || {
                let Ok(mut store) = make() else {
                    failed.fetch_add(1, Ordering::Relaxed);
                    return;
                };
                while let Ok(first) = rx.recv() {
                    let (mut events, mut waiters) = (Vec::new(), Vec::new());
                    let mut next = Some(first);
                    while let Some(msg) = next.take() {
                        match msg {
                            Msg::Event(e) => events.push(e),
                            Msg::Flush(reply) => waiters.push(reply),
                        }
                        if events.len() < MAX_BATCH {
                            next = rx.try_recv().ok();
                        }
                    }
                    if store.apply(&events).is_err() {
                        failed.fetch_add(1, Ordering::Relaxed);
                    }
                    for reply in waiters {
                        // The caller may have stopped waiting; that is fine.
                        let _ = reply.send(());
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            handle: Some(handle),
            failures,
        })
    }

    /// Queues events; returns at once.
    pub fn send(&self, events: impl IntoIterator<Item = HistoryEvent>) -> Result<(), HistoryError> {
        let tx = self.tx.as_ref().ok_or(HistoryError::WriterClosed)?;
        for event in events {
            tx.send(Msg::Event(event))
                .map_err(|_| HistoryError::WriterClosed)?;
        }
        Ok(())
    }

    /// Waits until everything queued so far is written.
    pub fn flush(&self) -> Result<(), HistoryError> {
        let tx = self.tx.as_ref().ok_or(HistoryError::WriterClosed)?;
        let (reply, done) = channel();
        tx.send(Msg::Flush(reply))
            .map_err(|_| HistoryError::WriterClosed)?;
        done.recv().map_err(|_| HistoryError::WriterClosed)
    }

    /// Number of batches that failed to write.
    pub fn failures(&self) -> u64 {
        self.failures.load(Ordering::Relaxed)
    }
}

impl Drop for HistoryWriter {
    fn drop(&mut self) {
        // Closing the channel lets the thread drain what is left and exit.
        self.tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
