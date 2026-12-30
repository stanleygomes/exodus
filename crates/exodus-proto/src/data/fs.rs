//! Files of the server's machine through a `com.superlogical.fs.fs` block
//! (a detached block that only moves files): a tar goes up with
//! `fs.upload_begin`, a tar comes down with `fs.download_begin`, each on a
//! `rex.data.bytes.v1` stream. The tar itself is the caller's business:
//! this module only carries bytes.
//!
//! Exercised against an isolated server (2026-12-30): an upload to an
//! existing directory puts each top-level entry inside it, merging into
//! directories already there and replacing files of the same name; a
//! download sends the tar, then an empty binary message, then closes with
//! 1000.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use super::handshake;
use super::upload::{BYTES_SUBPROTOCOL, upload_async, uuid4};
use crate::control::{Control, run_off_thread, spawn};
use crate::endpoint::Endpoint;
use crate::error::{Error, Result};
use crate::ids::{BlockId, SessionId};
use crate::ws::frame::{self, Message};

/// Flavor of the block that moves files.
pub const FS_FLAVOR: &str = "com.superlogical.fs.fs";
/// The biggest tar a download accepts (the agent's folder is small; a
/// runaway log must not fill the memory).
pub const MAX_DOWNLOAD: usize = 32 << 20;
/// How long a whole download may take before it is given up.
const DEADLINE: Duration = Duration::from_secs(60);

/// What the server must know about a tar before it arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TarShape {
    /// Top-level entries (at least 1).
    pub roots: usize,
    /// Files, directories and links in all, top-level ones included.
    pub entries: usize,
    /// Bytes of file content.
    pub size: u64,
}

#[derive(Deserialize)]
struct Created {
    block_id: BlockId,
}

#[derive(Deserialize)]
struct Ticket {
    ticket: String,
}

impl Control {
    /// Creates a detached fs block in `session` (relative paths start at
    /// the home directory). Close it with `close_block` when done.
    pub fn new_fs_block(
        &self,
        session: &SessionId,
    ) -> impl Future<Output = Result<BlockId>> + Send + use<> {
        let p = json!({ "session_id": session, "flavor": FS_FLAVOR, "label": "exodus-files" });
        let fut = self.call::<Created>("session.new_block", p);
        async move { Ok(fut.await?.block_id) }
    }

    /// Sends `tar` to `path` on the server's machine (an existing
    /// directory receives each top-level entry inside it).
    pub fn fs_upload(
        &self,
        session: &SessionId,
        block: &BlockId,
        path: &str,
        tar: Vec<u8>,
        shape: TarShape,
    ) -> impl Future<Output = Result<()>> + Send + use<> {
        let args = uuid4().map(|id| {
            json!({
                "ref": format!("upload:{id}"),
                "path": path,
                "roots": shape.roots,
                "entries": shape.entries,
                "size": shape.size,
            })
        });
        let fut =
            args.map(|a| self.block_method(session, block, "com.superlogical.fs.upload_begin", a));
        let endpoint = self.endpoint().clone();
        async move {
            let t: Ticket = serde_json::from_value(fut?.await?)?;
            let reader: Box<dyn std::io::Read + Send> = Box::new(std::io::Cursor::new(tar));
            upload_async(endpoint, t.ticket, reader).await.map(|_| ())
        }
    }

    /// Fetches `paths` (patterns allowed) as one tar. With `recursive`,
    /// directories come with everything in them.
    pub fn fs_download(
        &self,
        session: &SessionId,
        block: &BlockId,
        paths: &[String],
        recursive: bool,
    ) -> impl Future<Output = Result<Vec<u8>>> + Send + use<> {
        let args = uuid4().map(
            |id| json!({ "ref": format!("download:{id}"), "paths": paths, "recursive": recursive }),
        );
        let fut = args
            .map(|a| self.block_method(session, block, "com.superlogical.fs.download_begin", a));
        let endpoint = self.endpoint().clone();
        async move {
            let t: Ticket = serde_json::from_value(fut?.await?)?;
            run_off_thread(move || download(&endpoint, &t.ticket)).await
        }
    }
}

/// Reads a whole `rex.data.bytes.v1` stream opened with `ticket`
/// (blocking): binary messages until the empty one, then the close.
pub fn download(endpoint: &Endpoint, ticket: &str) -> Result<Vec<u8>> {
    let connector = endpoint.connector();
    let hello = handshake::hello(ticket)?;
    let (conn, _welcome) = super::handshake_on(connector.as_ref(), BYTES_SUBPROTOCOL, &hello)?;
    // A stuck stream must not hold the thread forever: a watchdog shuts it.
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let closer = conn.closer.clone();
    spawn("rex-download-watch", move || {
        if wait.recv_timeout(DEADLINE).is_err() {
            closer.close();
        }
    });
    let writer = Arc::new(Mutex::new(conn.writer));
    let mut reader = conn.reader;
    let mut out = Vec::new();
    let result = loop {
        match reader.read_message() {
            Ok(Message::Binary(b)) if b.is_empty() => {
                // End of its output: end ours, then wait for the close.
                let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                if let Err(e) = frame::write_frame(w.as_mut(), frame::OP_BINARY, &[]) {
                    break Err(e);
                }
            }
            Ok(Message::Binary(b)) => {
                if out.len() + b.len() > MAX_DOWNLOAD {
                    break Err(Error::Protocol("download too large".into()));
                }
                out.extend_from_slice(&b);
            }
            Ok(Message::Ping(p)) => {
                let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                if let Err(e) = frame::write_frame(w.as_mut(), frame::OP_PONG, &p) {
                    break Err(e);
                }
            }
            Ok(Message::Text(_)) => {}
            Ok(Message::Close(1000, _)) => {
                let mut w = writer.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = frame::write_frame(w.as_mut(), frame::OP_CLOSE, &1000u16.to_be_bytes());
                break Ok(std::mem::take(&mut out));
            }
            Ok(Message::Close(code, reason)) => break Err(Error::Closed { code, reason }),
            Err(e) => break Err(e),
        }
    };
    let _ = done.send(());
    conn.closer.close();
    result
}
