//! File upload to a terminal's machine (`terminal.upload_begin` plus a
//! `rex.data.bytes.v1` stream).
//!
//! The `llms.txt` of Rex names the stream but not its framing. Captured from
//! `rex cp` (2026-12-26): after the WELCOME the client sends the bytes as
//! binary messages, then an empty binary message to end its input; the
//! server closes with 1000 once the file is in place (any other close is a
//! failure). The server may send its own empty binary message (end of its
//! output); it carries nothing for an upload and is ignored.
//!
//! With `terminal.upload_begin`, once every file of a batch has arrived the
//! terminal types their paths as if pasted: the program in it sees the
//! file on its own machine.

use std::future::Future;
use std::io::{Read, Write};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::control::{Control, run_off_thread, spawn};
use crate::endpoint::Endpoint;
use crate::error::{Error, Result};
use crate::ids::{BlockId, SessionId};
use crate::ws::frame::{self, FrameReader, Message};

use super::handshake;

/// Subprotocol of byte streams (uploads, downloads, tunnels).
pub const BYTES_SUBPROTOCOL: &str = "rex.data.bytes.v1";
/// Most bytes per data message (the server's limit is 64 KiB).
const CHUNK: usize = 64 * 1024;
/// How long to wait for the server's verdict after the last byte.
const VERDICT_TIMEOUT: Duration = Duration::from_secs(60);

/// One file to send: its name on the other side, exact size and bytes.
pub struct UploadSource {
    /// File name; the server keeps only the last path component.
    pub name: String,
    /// Exact size in bytes (the server checks it).
    pub size: u64,
    /// Where the bytes come from.
    pub reader: Box<dyn Read + Send>,
}

impl std::fmt::Debug for UploadSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadSource")
            .field("name", &self.name)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

impl UploadSource {
    /// Bytes already in memory, such as a pasted image.
    pub fn from_bytes(name: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            name: name.into(),
            size: bytes.len() as u64,
            reader: Box::new(std::io::Cursor::new(bytes)),
        }
    }

    /// A regular file on this machine, sent under its own name.
    pub fn from_path(path: &std::path::Path) -> Result<Self> {
        let file = std::fs::File::open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() {
            return Err(Error::Protocol(format!(
                "{} is not a regular file",
                path.display()
            )));
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Ok(Self {
            name,
            size: meta.len(),
            reader: Box::new(file),
        })
    }
}

/// Ticket for one file's stream.
#[derive(Debug, Clone, Deserialize)]
pub struct UploadTicket {
    /// Single-use ticket for the data HELLO (secret).
    pub ticket: String,
    /// How long the ticket stays valid, in milliseconds.
    pub expires_in_ms: u64,
}

/// Place of a file in a batch whose paths are typed together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchSlot {
    /// Batch ID the client chose.
    pub id: String,
    /// Position from 0; paths are typed in this order.
    pub index: usize,
    /// How many files the batch has.
    pub count: usize,
}

impl Control {
    /// `terminal.upload_begin`: reserves `name` (`size` bytes) on the
    /// terminal's machine and returns the ticket for its stream.
    pub fn upload_begin(
        &self,
        session: &SessionId,
        block: &BlockId,
        name: &str,
        size: u64,
        batch: Option<&BatchSlot>,
    ) -> impl Future<Output = Result<UploadTicket>> + Send + use<> {
        let args = upload_args(name, size, batch);
        let fut = args.map(|args| {
            self.block_method(
                session,
                block,
                "com.superlogical.terminal.upload_begin",
                args,
            )
        });
        async move { Ok(serde_json::from_value(fut?.await?)?) }
    }

    /// Sends `files` to the terminal's machine as one batch, in order. When
    /// the last one arrives the terminal types their paths.
    pub fn upload_files(
        &self,
        session: &SessionId,
        block: &BlockId,
        files: Vec<UploadSource>,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let control = self.clone();
        let (session, block) = (session.clone(), block.clone());
        async move {
            let id = uuid4()?;
            let count = files.len();
            for (index, file) in files.into_iter().enumerate() {
                let slot = BatchSlot {
                    id: id.clone(),
                    index,
                    count,
                };
                let t = control
                    .upload_begin(&session, &block, &file.name, file.size, Some(&slot))
                    .await?;
                upload_async(control.endpoint().clone(), t.ticket, file.reader).await?;
            }
            Ok(())
        }
    }
}

fn upload_args(name: &str, size: u64, batch: Option<&BatchSlot>) -> Result<serde_json::Value> {
    let mut args = json!({
        "ref": format!("upload:{}", uuid4()?),
        "name": name,
        "size": size,
    });
    if let Some(b) = batch {
        args["batch"] = json!(b.id);
        args["index"] = json!(b.index);
        args["count"] = json!(b.count);
    }
    Ok(args)
}

/// A random (version 4) UUID in lower-case canonical form.
pub fn uuid4() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| Error::Protocol(format!("random uuid: {e}")))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

/// [`upload`] on a helper thread; works on any executor.
pub fn upload_async(
    endpoint: Endpoint,
    ticket: String,
    mut source: Box<dyn Read + Send>,
) -> impl Future<Output = Result<u64>> + Send + 'static {
    run_off_thread(move || upload(&endpoint, &ticket, &mut source))
}

type Writer = Arc<Mutex<Box<dyn Write + Send>>>;

/// Sends everything `source` holds on a `rex.data.bytes.v1` stream opened
/// with `ticket` (blocking). Returns the bytes sent once the server says
/// the upload is complete.
pub fn upload(endpoint: &Endpoint, ticket: &str, source: &mut dyn Read) -> Result<u64> {
    let connector = endpoint.connector();
    let hello = handshake::hello(ticket)?;
    let (conn, _welcome) = super::handshake_on(connector.as_ref(), BYTES_SUBPROTOCOL, &hello)?;
    let writer: Writer = Arc::new(Mutex::new(conn.writer));
    let verdict = watch(conn.reader, Arc::clone(&writer));
    let sent = send_all(source, &writer, &verdict);
    let result = sent.and_then(|n| {
        let close = verdict
            .recv_timeout(VERDICT_TIMEOUT)
            .map_err(|_| Error::TimedOut("upload verdict"))?;
        finish(close, &writer).map(|()| n)
    });
    conn.closer.close();
    result
}

/// The server's last word: its close frame, or the read error.
type Verdict = mpsc::Receiver<Result<(u16, String)>>;

/// Reads the connection on a helper thread: answers pings and reports the
/// close (or the error) once.
fn watch<R: std::io::BufRead + Send + 'static>(
    mut reader: FrameReader<R>,
    writer: Writer,
) -> Verdict {
    let (tx, rx) = mpsc::sync_channel(1);
    let thread_tx = tx.clone();
    let spawned = spawn("rex-upload", move || {
        let end = loop {
            match reader.read_message() {
                Ok(Message::Ping(p)) => {
                    let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Err(e) = frame::write_frame(w.as_mut(), frame::OP_PONG, &p) {
                        break Err(e);
                    }
                }
                Ok(Message::Binary(_) | Message::Text(_)) => {}
                Ok(Message::Close(code, reason)) => break Ok((code, reason)),
                Err(e) => break Err(e),
            }
        };
        let _ = thread_tx.try_send(end);
    });
    if !spawned {
        let _ = tx.try_send(Err(Error::Disconnected));
    }
    rx
}

/// Writes the bytes in messages of up to [`CHUNK`], then the empty message
/// that ends the input. Stops early if the server already closed.
fn send_all(source: &mut dyn Read, writer: &Writer, verdict: &Verdict) -> Result<u64> {
    let mut buf = vec![0u8; CHUNK];
    let mut sent = 0u64;
    loop {
        let n = match source.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        if let Ok(early) = verdict.try_recv() {
            return Err(refused(early));
        }
        let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
        frame::write_frame(w.as_mut(), frame::OP_BINARY, &buf[..n])?;
        if n == 0 {
            return Ok(sent);
        }
        sent += n as u64;
    }
}

/// 1000 = the file is in place; answer the close. Anything else failed.
fn finish(close: Result<(u16, String)>, writer: &Writer) -> Result<()> {
    match close? {
        (1000, _) => {
            let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
            let _ = frame::write_frame(w.as_mut(), frame::OP_CLOSE, &1000u16.to_be_bytes());
            Ok(())
        }
        (code, reason) => Err(Error::Closed { code, reason }),
    }
}

/// A close (or error) that came before the input ended is a failure, even
/// with 1000.
fn refused(early: Result<(u16, String)>) -> Error {
    match early {
        Ok((code, reason)) => Error::Closed { code, reason },
        Err(e) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_is_canonical_v4() {
        let u = uuid4().unwrap();
        assert_eq!(u.len(), 36);
        assert_eq!(u.as_bytes()[14], b'4');
        assert!(matches!(u.as_bytes()[19], b'8' | b'9' | b'a' | b'b'));
        assert!(u.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        assert_eq!(u, u.to_lowercase());
        assert_ne!(u, uuid4().unwrap());
    }

    #[test]
    fn args_carry_the_batch() {
        let slot = BatchSlot {
            id: "b".into(),
            index: 1,
            count: 2,
        };
        let a = upload_args("x.png", 3, Some(&slot)).unwrap();
        assert!(a["ref"].as_str().unwrap().starts_with("upload:"));
        assert_eq!(a["size"], 3);
        assert_eq!(
            (a["index"].clone(), a["count"].clone()),
            (json!(1), json!(2))
        );
        let solo = upload_args("x.png", 3, None).unwrap();
        assert!(solo.get("batch").is_none());
    }
}
