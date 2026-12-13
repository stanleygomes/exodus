//! Terminal data connection (`/api/data`, `rex.data.terminal.v1`).
//!
//! One reader thread per stream. It strips Rex's in-band messages into typed
//! [`DataEvent`]s, counts consumed bytes, and resumes from the exact byte
//! after a drop (no new snapshot, nothing lost or repeated).

pub mod handshake;
pub mod parser;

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
        let (conn, welcome) = handshake_on(connector.as_ref(), &hello)?;
        let (tx, rx) = async_channel::bounded(CHANNEL_CAPACITY);
        let ctl = Arc::new(Ctl {
            writer: Mutex::new(None),
            closer: Mutex::new(None),
            stop: AtomicBool::new(false),
            consumed: AtomicU64::new(0),
            resumes: AtomicU64::new(0),
            end: Mutex::new(None),
        });
        let thread_ctl = Arc::clone(&ctl);
        let reader = install(&ctl, conn);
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

    /// Ends the stream (close 1000).
    pub fn close(&self) {
        self.ctl.stop.store(true, Ordering::SeqCst);
        if let Some(w) = Ctl::lock(&self.ctl.writer).as_mut() {
            let _ = frame::write_frame(w, frame::OP_CLOSE, &1000u16.to_be_bytes());
        }
        self.interrupt();
    }
}

impl Drop for DataStream {
    fn drop(&mut self) {
        self.close();
    }
}

type Reader = FrameReader<std::io::BufReader<Box<dyn std::io::Read + Send>>>;

fn handshake_on(connector: &dyn Connector, first: &[u8]) -> Result<(WsConn, DataWelcome)> {
    let mut conn = ws::connect(
        connector,
        "/api/data",
        TERMINAL_SUBPROTOCOL,
        MAX_DATA_MESSAGE,
    )?;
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

/// Stores the writer/closer of a new connection; returns its reader.
fn install(ctl: &Ctl, conn: WsConn) -> Reader {
    *Ctl::lock(&ctl.writer) = Some(conn.writer);
    *Ctl::lock(&ctl.closer) = Some(conn.closer);
    conn.reader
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
                reader = install(ctl, conn);
                ctl.resumes.fetch_add(1, Ordering::Relaxed);
            }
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

fn pong(ctl: &Ctl, payload: &[u8]) {
    if let Some(w) = Ctl::lock(&ctl.writer).as_mut() {
        let _ = frame::write_frame(w, frame::OP_PONG, payload);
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
        match handshake_on(connector, &msg) {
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
