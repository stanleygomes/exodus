//! A scripted WebSocket server for the data protocol, on a private Unix
//! socket. Lets tests control timing (slow welcome, endless output) that a
//! real Rex server can't be told to produce.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use exodus_proto::{DataTicket, Endpoint};

pub const NONCE: u64 = 42;
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
/// Valid 16-byte base64url ticket.
const TICKET: &str = "ABAq2eiUNlcZ1MRvsTg69A";

/// What to do with the n-th connection once its handshake is done.
pub type Script = dyn Fn(usize, UnixStream) + Send + Sync;

pub struct FakeData {
    dir: PathBuf,
    pub endpoint: Endpoint,
}

impl FakeData {
    /// `welcome_delay(n)` is how long connection `n` waits before WELCOME.
    pub fn start(
        welcome_delay: impl Fn(usize) -> Duration + Send + Sync + 'static,
        script: impl Fn(usize, UnixStream) + Send + Sync + 'static,
    ) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "exodus-fake-{}-{:p}",
            std::process::id(),
            &welcome_delay
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("d.sock");
        let listener = UnixListener::bind(&sock).unwrap();
        let script: Arc<Script> = Arc::new(script);
        let delay = Arc::new(welcome_delay);
        std::thread::spawn(move || {
            for (n, conn) in listener.incoming().enumerate() {
                let Ok(conn) = conn else { return };
                let (script, delay) = (Arc::clone(&script), Arc::clone(&delay));
                std::thread::spawn(move || {
                    if let Some(s) = upgrade_and_welcome(conn, delay(n)) {
                        script(n, s);
                    }
                });
            }
        });
        Self {
            dir,
            endpoint: Endpoint::Unix(sock),
        }
    }

    pub fn ticket(&self) -> DataTicket {
        DataTicket {
            session_id: None,
            block_id: None,
            ticket: TICKET.into(),
            expires_in_ms: 0,
        }
    }
}

impl Drop for FakeData {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn upgrade_and_welcome(mut s: UnixStream, delay: Duration) -> Option<UnixStream> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let key = head
        .lines()
        .find_map(|l| l.strip_prefix("Sec-WebSocket-Key: "))?
        .trim()
        .to_owned();
    let mut sha = sha1_smol::Sha1::new();
    sha.update(key.as_bytes());
    sha.update(GUID.as_bytes());
    let accept = STANDARD.encode(sha.digest().bytes());
    let resp = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\nSec-WebSocket-Protocol: rex.data.terminal.v1\r\n\r\n"
    );
    s.write_all(resp.as_bytes()).ok()?;
    read_client_frame(&mut s)?;
    std::thread::sleep(delay);
    let mut welcome = vec![0x81u8];
    welcome.extend([7u8; 16]);
    welcome.extend([0u8; 3]);
    welcome.extend(5000u32.to_le_bytes());
    welcome.extend(NONCE.to_le_bytes());
    send_binary(&mut s, &welcome).ok()?;
    Some(s)
}

/// Reads one masked client frame; returns its payload (`None` on EOF).
pub fn read_client_frame(s: &mut UnixStream) -> Option<Vec<u8>> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h).ok()?;
    let len = usize::from(h[1] & 0x7F);
    let mut mask = [0u8; 4];
    s.read_exact(&mut mask).ok()?;
    let mut payload = vec![0u8; len];
    s.read_exact(&mut payload).ok()?;
    payload
        .iter_mut()
        .enumerate()
        .for_each(|(i, b)| *b ^= mask[i % 4]);
    Some(payload)
}

/// Sends one unmasked binary frame (payload under 64 KiB).
pub fn send_binary(s: &mut UnixStream, payload: &[u8]) -> std::io::Result<()> {
    let mut f = vec![0x82u8];
    match u16::try_from(payload.len()) {
        Ok(n) if payload.len() >= 126 => {
            f.push(126);
            f.extend(n.to_be_bytes());
        }
        _ => f.push(payload.len() as u8),
    }
    f.extend_from_slice(payload);
    s.write_all(&f)
}

/// GHOSTSNP snapshot followed by the first resize message.
pub fn snapshot_chunk() -> Vec<u8> {
    let mut v = b"GHOSTSNP\x01\x00snap".to_vec();
    v.extend(
        format!("\x1b_rex1;{NONCE};{{\"type\":\"resize\",\"cols\":80,\"rows\":24}}\x1b\\")
            .into_bytes(),
    );
    v
}
