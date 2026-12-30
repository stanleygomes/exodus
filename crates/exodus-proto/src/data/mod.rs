//! Data connections (`/api/data`): the terminal stream
//! (`rex.data.terminal.v1`) and file uploads ([`upload`]).
//!
//! One reader thread per stream. It strips Rex's in-band messages into typed
//! [`DataEvent`]s, counts consumed bytes, and resumes from the exact byte
//! after a drop (no new snapshot, nothing lost or repeated).

pub mod fs;
pub mod handshake;
pub mod parser;
#[cfg(test)]
mod tests;
pub mod tunnel;
pub mod upload;

use std::future::Future;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use bytes::Bytes;
use serde::Deserialize;

use crate::control::session::{DataTicket, TERMINAL_SUBPROTOCOL};
use crate::control::{run_off_thread, spawn};
use crate::endpoint::{Closer, Connector, Endpoint};
use crate::error::{Error, Result};
use crate::ws::frame::{self, FrameReader, Message};
use crate::ws::{self, WsConn};
use handshake::DataWelcome;
use parser::StreamParser;

/// Each data message holds at most 64 KiB; leave room.
const MAX_DATA_MESSAGE: usize = 1 << 20;
/// Chunks buffered toward the consumer before the reader blocks (backpressure).
const CHANNEL_CAPACITY: usize = 256;

/// What a terminal stream yields (contract shared with `exodus-term`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataEvent {
    /// Ghostty snapshot (`GHOSTSNP`...), exactly as received. First event only.
    Snapshot(Vec<u8>),
    /// Raw VT bytes from the PTY, Rex messages removed.
    Output(Bytes),
    /// PTY size; one right after the snapshot and one per change.
    Size {
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
    /// Default colors; each replaces the previous one.
    Theme(Theme),
    /// The terminal's program exited (the stream stays open).
    Exit {
        /// Exit code, -1 for a signal.
        exit_code: i32,
    },
    /// A Rex message of a known type (`resize`, `theme`, `child_exited`) was
    /// malformed and skipped, so the size/theme/exit state the app tracks may
    /// be stale. The app must re-sync (re-read the block's size and theme, or
    /// reopen the stream with a new ticket). Unknown types are still ignored.
    Resync {
        /// The `type` of the message that failed to parse.
        message_type: String,
    },
}

/// Terminal default colors (`RRGGBB` or `#RRGGBB`; `None` = built-in).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Theme {
    /// Default text color.
    pub foreground: Option<String>,
    /// Default background color.
    pub background: Option<String>,
    /// Cursor color.
    pub cursor: Option<String>,
    /// Palette changes as `index=RRGGBB`.
    #[serde(default, deserialize_with = "crate::control::session::null_vec")]
    pub palette: Vec<String>,
    /// `light`, `dark`, or `None` (decide from background).
    pub scheme: Option<String>,
}

/// Why a stream ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamEnd {
    /// Closed normally (by us or by the server with 1000).
    Closed,
    /// The block closed (4000): don't reconnect.
    BlockClosed,
    /// The server wants a new stream (1013): get a new ticket.
    ReconnectRequired,
    /// Anything else, including a failed resume.
    Failed(String),
}

struct Ctl {
    /// Kept so `close()` can wake a reader blocked on a full channel.
    events_tx: Sender<DataEvent>,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    closer: Mutex<Option<Closer>>,
    stop: AtomicBool,
    consumed: AtomicU64,
    resumes: AtomicU64,
    end: Mutex<Option<StreamEnd>>,
}

impl Ctl {
    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An open terminal stream. Dropping it closes the stream (status 1000).
pub struct DataStream {
    events: Receiver<DataEvent>,
    ctl: Arc<Ctl>,
}

impl std::fmt::Debug for DataStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataStream")
            .field("consumed", &self.bytes_consumed())
            .finish_non_exhaustive()
    }
}

impl DataStream {
    /// Opens a stream with a ticket from `data.connect`/`bootstrap` (blocking).
    pub fn open(endpoint: &Endpoint, ticket: &DataTicket) -> Result<Self> {
        let connector = endpoint.connector();
        let hello = handshake::hello(&ticket.ticket)?;
        let (conn, welcome) = handshake_on(connector.as_ref(), TERMINAL_SUBPROTOCOL, &hello)?;
        let (tx, rx) = async_channel::bounded(CHANNEL_CAPACITY);
        let ctl = Arc::new(Ctl {
            events_tx: tx.clone(),
            writer: Mutex::new(None),
            closer: Mutex::new(None),
            stop: AtomicBool::new(false),
            consumed: AtomicU64::new(0),
            resumes: AtomicU64::new(0),
            end: Mutex::new(None),
        });
        let thread_ctl = Arc::clone(&ctl);
        let Some(reader) = install(&ctl, conn) else {
            return Err(Error::Disconnected);
        };
        spawn("rex-data", move || {
            let end = run(reader, welcome, connector.as_ref(), &thread_ctl, &tx);
            tracing::debug!(?end, "data stream ended");
            *Ctl::lock(&thread_ctl.end) = Some(end);
            tx.close();
        });
        Ok(Self { events: rx, ctl })
    }

    /// [`DataStream::open`] on a helper thread; works on any executor.
    pub fn open_async(
        endpoint: Endpoint,
        ticket: DataTicket,
    ) -> impl Future<Output = Result<Self>> + Send + 'static {
        run_off_thread(move || Self::open(&endpoint, &ticket))
    }

    /// Stream events, in order. Ends when the stream ends.
    pub fn events(&self) -> Receiver<DataEvent> {
        self.events.clone()
    }

    /// Why the stream ended, once it has.
    pub fn end_reason(&self) -> Option<StreamEnd> {
        Ctl::lock(&self.ctl.end).clone()
    }

    /// Stream bytes consumed so far, across every connection.
    pub fn bytes_consumed(&self) -> u64 {
        self.ctl.consumed.load(Ordering::Relaxed)
    }

    /// How many times the stream resumed after a dropped connection.
    pub fn resumes(&self) -> u64 {
        self.ctl.resumes.load(Ordering::Relaxed)
    }

    /// Drops the socket without a close frame (as a network loss would); the
    /// stream resumes on a new connection by itself.
    pub fn interrupt(&self) {
        if let Some(c) = Ctl::lock(&self.ctl.closer).as_ref() {
            c.close();
        }
    }

    /// Ends the stream (close 1000). Never blocks on the network: the close
    /// frame and the socket shutdown happen on a helper thread.
    pub fn close(&self) {
        self.ctl.stop.store(true, Ordering::SeqCst);
        // Wakes a reader blocked sending to a consumer that stopped draining.
        self.ctl.events_tx.close();
        let ctl = Arc::clone(&self.ctl);
        if !spawn("rex-data-close", move || ctl.shutdown()) {
            self.interrupt();
        }
    }
}

impl Ctl {
    /// Best-effort close frame, then the socket goes down.
    fn shutdown(&self) {
        // `try_lock`: a pong stuck on a full socket must not delay the close.
        if let Ok(mut w) = self.writer.try_lock()
            && let Some(w) = w.as_mut()
        {
            let _ = frame::write_frame(w, frame::OP_CLOSE, &1000u16.to_be_bytes());
        }
        if let Some(c) = Self::lock(&self.closer).as_ref() {
            c.close();
        }
    }
}

impl Drop for DataStream {
    fn drop(&mut self) {
        self.close();
    }
}

type Reader = FrameReader<std::io::BufReader<Box<dyn std::io::Read + Send>>>;

/// Opens `/api/data` with `subprotocol` and sends HELLO or RESUME.
pub(crate) fn handshake_on(
    connector: &dyn Connector,
    subprotocol: &str,
    first: &[u8],
) -> Result<(WsConn, DataWelcome)> {
    let mut conn = ws::connect(connector, "/api/data", subprotocol, MAX_DATA_MESSAGE)?;
    frame::write_frame(&mut conn.writer, frame::OP_BINARY, first)?;
    match conn.reader.read_message()? {
        Message::Binary(b) => {
            let welcome = handshake::parse_answer(&b)?;
            Ok((conn, welcome))
        }
        Message::Close(code, reason) => Err(Error::Closed { code, reason }),
        other => Err(Error::Protocol(format!(
            "expected data welcome, got {other:?}"
        ))),
    }
}

/// Stores the writer/closer of a new connection and returns its reader.
///
/// Returns `None` (and shuts the connection) if the stream was closed
/// meanwhile. `stop` is re-checked under the `closer` mutex, which
/// `Ctl::shutdown` also takes after setting it, so a late resume can't leak.
fn install(ctl: &Ctl, conn: WsConn) -> Option<Reader> {
    let mut closer = Ctl::lock(&ctl.closer);
    if ctl.stop.load(Ordering::SeqCst) {
        conn.closer.close();
        return None;
    }
    *Ctl::lock(&ctl.writer) = Some(conn.writer);
    *closer = Some(conn.closer);
    Some(conn.reader)
}

enum Outcome {
    Closed(u16, String),
    Dropped,
    ConsumerGone,
}

fn run(
    mut reader: Reader,
    mut welcome: DataWelcome,
    connector: &dyn Connector,
    ctl: &Ctl,
    tx: &Sender<DataEvent>,
) -> StreamEnd {
    let mut parser = StreamParser::new(welcome.nonce);
    loop {
        let outcome = pump(&mut reader, &mut parser, ctl, tx);
        if ctl.stop.load(Ordering::SeqCst) {
            return StreamEnd::Closed;
        }
        match outcome {
            Outcome::ConsumerGone => return StreamEnd::Closed,
            Outcome::Closed(1000, _) => return StreamEnd::Closed,
            Outcome::Closed(4000, _) => return StreamEnd::BlockClosed,
            Outcome::Closed(1013, _) => return StreamEnd::ReconnectRequired,
            Outcome::Closed(1001, reason) if reason != "keepalive timeout" => {
                return StreamEnd::Failed(reason);
            }
            Outcome::Closed(1001, _) | Outcome::Dropped => {}
            Outcome::Closed(code, reason) => return StreamEnd::Failed(format!("{code} {reason}")),
        }
        match resume(connector, &welcome, ctl) {
            Ok((conn, next)) => {
                welcome = next;
                let Some(next_reader) = install(ctl, conn) else {
                    return StreamEnd::Closed;
                };
                reader = next_reader;
                ctl.resumes.fetch_add(1, Ordering::Relaxed);
            }
            Err(_) if ctl.stop.load(Ordering::SeqCst) => return StreamEnd::Closed,
            Err(e) => return StreamEnd::Failed(format!("resume failed: {e}")),
        }
    }
}

/// Reads until the connection ends. Counts a message only once it is parsed.
fn pump(
    reader: &mut Reader,
    parser: &mut StreamParser,
    ctl: &Ctl,
    tx: &Sender<DataEvent>,
) -> Outcome {
    loop {
        match reader.read_message() {
            Ok(Message::Binary(chunk)) => {
                if !deliver(parser, &chunk, ctl, tx) {
                    return Outcome::ConsumerGone;
                }
            }
            Ok(Message::Ping(p)) => pong(ctl, &p),
            Ok(Message::Text(_)) => warn_text(),
            Ok(Message::Close(code, reason)) => return Outcome::Closed(code, reason),
            Err(e) => return dropped(&e),
        }
    }
}

/// Parses one chunk and hands its events over; false if nobody listens.
fn deliver(parser: &mut StreamParser, chunk: &[u8], ctl: &Ctl, tx: &Sender<DataEvent>) -> bool {
    for ev in parser.feed(chunk) {
        if tx.send_blocking(ev).is_err() {
            return false;
        }
    }
    ctl.consumed
        .fetch_add(chunk.len() as u64, Ordering::Relaxed);
    true
}

fn warn_text() {
    tracing::warn!("unexpected text on data connection");
}

fn dropped(e: &Error) -> Outcome {
    tracing::debug!(error = %e, "data connection dropped");
    Outcome::Dropped
}

/// Answers a ping. A failed (or timed out) write may leave half a frame on the
/// wire, so the connection is dropped and the stream resumes on a new one.
fn pong(ctl: &Ctl, payload: &[u8]) {
    let failed = match Ctl::lock(&ctl.writer).as_mut() {
        Some(w) => frame::write_frame(w, frame::OP_PONG, payload).is_err(),
        None => false,
    };
    if failed && let Some(c) = Ctl::lock(&ctl.closer).as_ref() {
        c.close();
    }
}

/// Resumes with backoff until the server's grace period runs out.
fn resume(
    connector: &dyn Connector,
    last: &DataWelcome,
    ctl: &Ctl,
) -> Result<(WsConn, DataWelcome)> {
    let deadline = Instant::now() + Duration::from_millis(u64::from(last.grace_ms.max(1000)));
    let mut wait = Duration::from_millis(50);
    loop {
        let consumed = ctl.consumed.load(Ordering::Relaxed);
        let msg = handshake::resume(&last.token, consumed);
        match handshake_on(connector, TERMINAL_SUBPROTOCOL, &msg) {
            Ok((conn, welcome)) if welcome.nonce == last.nonce => {
                tracing::info!(consumed, "data stream resumed");
                return Ok((conn, welcome));
            }
            Ok(_) => return Err(Error::Protocol("resume changed the channel nonce".into())),
            Err(e @ (Error::Rejected(_) | Error::Closed { .. })) => return Err(e),
            Err(e) if Instant::now() + wait > deadline || ctl.stop.load(Ordering::SeqCst) => {
                return Err(e);
            }
            Err(e) => tracing::debug!(error = %e, "resume attempt failed; retrying"),
        }
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_secs(2));
    }
}
