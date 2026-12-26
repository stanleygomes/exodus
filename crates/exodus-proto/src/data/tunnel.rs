//! The local end of a dial tunnel (`ssh -L` through Rex): listens on this
//! machine and relays every accepted TCP connection over its own
//! `rex.data.bytes.v1` stream to the tunnel block.
//!
//! Captured from `rex forward new` (2026-12-26): per connection the client
//! calls `data.connect` with a fresh `data_ref_id` `conn:<id>` and the
//! bytes subprotocol. Bytes go both ways as binary messages; an empty
//! binary message ends that direction (half close). Once both directions
//! ended the client closes with 1000. Closing the block on the server
//! (`block.close`) ends the forward on the next connection it tries.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;

use serde_json::json;

use super::handshake;
use super::upload::BYTES_SUBPROTOCOL;
use crate::control::session::DataTicket;
use crate::control::{Control, spawn};
use crate::endpoint::Closer;
use crate::error::{Error, Result};
use crate::ids::{BlockId, SessionId};
use crate::ws::frame::{self, FrameReader, Message};

/// Most bytes per data message (the server's limit is 64 KiB).
const CHUNK: usize = 64 * 1024;
/// Pause after a failed accept (such as out of file descriptors).
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// A running forward. Dropping it stops listening and cuts its connections
/// (the block stays on the server: close it with `Control::close_block`).
pub struct Forward {
    shared: Arc<Shared>,
    local: SocketAddr,
}

struct Shared {
    control: Mutex<Control>,
    session: SessionId,
    block: BlockId,
    stop: AtomicBool,
    live: AtomicUsize,
    /// Open connections by id, to cut them on stop.
    socks: Mutex<HashMap<u64, Open>>,
    next: AtomicU64,
}

/// One relayed connection: the local socket and, once it's up, the
/// stream to the server.
struct Open {
    tcp: TcpStream,
    ws: Option<Closer>,
}

impl Open {
    fn cut(&self) {
        let _ = self.tcp.shutdown(Shutdown::Both);
        if let Some(ws) = &self.ws {
            ws.close();
        }
    }
}

impl std::fmt::Debug for Forward {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Forward")
            .field("local", &self.local)
            .field("block", &self.shared.block)
            .finish_non_exhaustive()
    }
}

impl Forward {
    /// Starts relaying what `listener` accepts to the tunnel `block`.
    pub fn start(
        listener: TcpListener,
        control: Control,
        session: SessionId,
        block: BlockId,
    ) -> Result<Self> {
        let local = listener.local_addr()?;
        let shared = Arc::new(Shared {
            control: Mutex::new(control),
            session,
            block,
            stop: AtomicBool::new(false),
            live: AtomicUsize::new(0),
            socks: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
        });
        let s = Arc::clone(&shared);
        if !spawn("rex-tunnel-accept", move || accept_loop(&listener, &s)) {
            return Err(Error::Protocol("could not start the tunnel thread".into()));
        }
        Ok(Self { shared, local })
    }

    /// Where it listens.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// The tunnel block.
    #[must_use]
    pub fn block(&self) -> &BlockId {
        &self.shared.block
    }

    /// Connections being relayed now.
    #[must_use]
    pub fn connections(&self) -> usize {
        self.shared.live.load(Ordering::Relaxed)
    }

    /// The control reconnected: new connections go through `control`.
    pub fn set_control(&self, control: Control) {
        *lock(&self.shared.control) = control;
    }

    /// Stops and closes the tunnel block on the server, waiting up to
    /// `timeout` for the answer (for an app that is quitting: a request
    /// only queued would die with the process and leave the block orphaned).
    pub fn close(self, timeout: Duration) -> Result<()> {
        self.stop();
        let control = lock(&self.shared.control).clone();
        let payload = json!({ "session_id": self.shared.session, "block_id": self.shared.block });
        let (tx, rx) = mpsc::channel();
        let spawned = spawn("rex-tunnel-close", move || {
            let _ = tx.send(control.call_blocking::<serde_json::Value>("block.close", payload));
        });
        if !spawned {
            return Err(Error::Protocol("could not start the close thread".into()));
        }
        rx.recv_timeout(timeout)
            .map_err(|_| Error::TimedOut("tunnel close"))?
            .map(|_| ())
    }

    /// Stops listening and cuts every connection.
    pub fn stop(&self) {
        if self.shared.stop.swap(true, Ordering::SeqCst) {
            return;
        }
        // Wakes the blocked accept so it sees the flag.
        let _ = TcpStream::connect(self.local);
        for (_, open) in lock(&self.shared.socks).drain() {
            open.cut();
        }
    }
}

impl Drop for Forward {
    fn drop(&mut self) {
        self.stop();
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    for incoming in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let tcp = match incoming {
            Ok(tcp) => tcp,
            Err(e) => {
                // Out of file descriptors and the like: don't spin.
                tracing::debug!(error = %e, "tunnel accept failed");
                std::thread::sleep(ACCEPT_BACKOFF);
                continue;
            }
        };
        let _ = tcp.set_nodelay(true);
        let id = shared.next.fetch_add(1, Ordering::Relaxed);
        let Ok(copy) = tcp.try_clone() else { continue };
        lock(&shared.socks).insert(
            id,
            Open {
                tcp: copy,
                ws: None,
            },
        );
        // A stop between the check above and the insert missed this one.
        if shared.stop.load(Ordering::SeqCst) {
            if let Some(open) = lock(&shared.socks).remove(&id) {
                open.cut();
            }
            return;
        }
        let s = Arc::clone(shared);
        spawn("rex-tunnel-conn", move || {
            s.live.fetch_add(1, Ordering::Relaxed);
            if let Err(e) = relay(&s, id, tcp) {
                tracing::debug!(error = %e, block = %s.block, "tunnel connection ended");
            }
            lock(&s.socks).remove(&id);
            s.live.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

/// One TCP connection over its own bytes stream, until both sides end.
fn relay(shared: &Shared, id: u64, tcp: TcpStream) -> Result<()> {
    let control = lock(&shared.control).clone();
    let ticket: DataTicket = control.call_blocking(
        "data.connect",
        json!({
            "session_id": shared.session,
            "block_id": shared.block,
            "data_ref_id": conn_ref()?,
            "subprotocol": BYTES_SUBPROTOCOL,
        }),
    )?;
    let hello = handshake::hello(&ticket.ticket)?;
    let connector = control.endpoint().connector();
    let (conn, _) = super::handshake_on(connector.as_ref(), BYTES_SUBPROTOCOL, &hello)?;
    match lock(&shared.socks).get_mut(&id) {
        Some(open) => open.ws = Some(conn.closer.clone()),
        // Stopped while connecting.
        None => {
            conn.closer.close();
            return Ok(());
        }
    }
    let writer: Writer = Arc::new(Mutex::new(conn.writer));
    let ends = Arc::new(Ends::default());
    let up = (tcp.try_clone()?, Arc::clone(&writer), Arc::clone(&ends));
    spawn("rex-tunnel-up", move || upstream(up.0, &up.1, &up.2));
    let result = downstream(conn.reader, &tcp, &writer, &ends);
    let _ = tcp.shutdown(Shutdown::Both);
    conn.closer.close();
    result
}

/// Which directions ended, and whether the close went out.
#[derive(Default)]
struct Ends {
    up: AtomicBool,
    down: AtomicBool,
    closed: AtomicBool,
}

impl Ends {
    /// Both directions ended: send the 1000 close (once).
    fn maybe_close(&self, writer: &Writer) {
        let both = self.up.load(Ordering::SeqCst) && self.down.load(Ordering::SeqCst);
        if both && !self.closed.swap(true, Ordering::SeqCst) {
            let _ = write(writer, frame::OP_CLOSE, &1000u16.to_be_bytes());
        }
    }
}

fn write(writer: &Writer, op: u8, payload: &[u8]) -> Result<()> {
    frame::write_frame(lock(writer).as_mut(), op, payload)
}

/// Local program → server, then the empty message that ends it.
fn upstream(mut tcp: TcpStream, writer: &Writer, ends: &Ends) {
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = match tcp.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => 0,
        };
        // After the server's close nothing more may go out.
        if ends.closed.load(Ordering::SeqCst) {
            return;
        }
        if write(writer, frame::OP_BINARY, &buf[..n]).is_err() || n == 0 {
            break;
        }
    }
    ends.up.store(true, Ordering::SeqCst);
    ends.maybe_close(writer);
}

/// Server → local program, until the server closes.
fn downstream<R: std::io::BufRead>(
    mut reader: FrameReader<R>,
    mut tcp: &TcpStream,
    writer: &Writer,
    ends: &Ends,
) -> Result<()> {
    loop {
        match reader.read_message()? {
            Message::Binary(b) if b.is_empty() => {
                let _ = tcp.shutdown(Shutdown::Write);
                ends.down.store(true, Ordering::SeqCst);
                ends.maybe_close(writer);
            }
            Message::Binary(b) => tcp.write_all(&b)?,
            Message::Ping(p) => write(writer, frame::OP_PONG, &p)?,
            Message::Text(_) => {}
            Message::Close(1000, _) => {
                if !ends.closed.swap(true, Ordering::SeqCst) {
                    let _ = write(writer, frame::OP_CLOSE, &1000u16.to_be_bytes());
                }
                return Ok(());
            }
            Message::Close(code, reason) => return Err(Error::Closed { code, reason }),
        }
    }
}

/// A fresh `conn:` data reference, like the CLI's (26 base32 letters).
fn conn_ref() -> Result<String> {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).map_err(|e| Error::Protocol(format!("random id: {e}")))?;
    let mut bits = 0u32;
    let mut have = 0u32;
    let mut out = String::from("conn:");
    for byte in raw {
        bits = (bits << 8) | u32::from(byte);
        have += 8;
        while have >= 5 {
            have -= 5;
            out.push(char::from(ALPHABET[((bits >> have) & 31) as usize]));
        }
    }
    if have > 0 {
        out.push(char::from(ALPHABET[((bits << (5 - have)) & 31) as usize]));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conn_ref_is_like_the_cli() {
        let r = conn_ref().unwrap();
        let id = r.strip_prefix("conn:").unwrap();
        assert_eq!(id.len(), 26);
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b))
        );
        assert_ne!(r, conn_ref().unwrap());
    }
}
