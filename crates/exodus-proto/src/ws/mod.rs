//! Minimal WebSocket client: HTTP/1.1 upgrade plus framing.
//!
//! Rex needs only a small, uncompressed subset of RFC 6455, so this is
//! hand-written (about 300 lines) instead of pulling a full WebSocket stack
//! and async runtime. See the crate README for the reasoning.

pub mod frame;

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use crate::endpoint::{Closer, Connector};
use crate::error::{Error, Result};
use frame::FrameReader;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const MAX_HEADER_BYTES: usize = 16 * 1024;
/// Most of a 401/403 body kept for the error message.
const MAX_ERROR_BODY: usize = 4096;

/// An upgraded WebSocket connection, split into halves.
pub struct WsConn {
    /// Read half (whole messages).
    pub reader: FrameReader<BufReader<Box<dyn Read + Send>>>,
    /// Write half (raw; use [`frame::write_frame`]).
    pub writer: Box<dyn Write + Send>,
    /// Shuts both halves down.
    pub closer: Closer,
}

/// Opens a connection through `connector` and upgrades it at `path`.
pub fn connect(
    connector: &dyn Connector,
    path: &str,
    subprotocol: &str,
    max_message: usize,
) -> Result<WsConn> {
    let conn = connector.open()?;
    let mut reader = BufReader::new(conn.reader);
    let mut writer = conn.writer;
    let key = random_key()?;
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: Upgrade\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Protocol: {subprotocol}\r\n\
         User-Agent: exodus/{version}\r\n\r\n",
        host = connector.host(),
        version = env!("CARGO_PKG_VERSION"),
    );
    writer.write_all(request.as_bytes())?;
    writer.flush()?;
    let head = read_head(&mut reader)?;
    if let Some(status) = refused_status(&head) {
        return Err(Error::Unauthorized {
            status,
            message: read_error_body(&head, &mut reader),
        });
    }
    check_response(&head, &key, subprotocol)?;
    Ok(WsConn {
        reader: FrameReader::new(reader, max_message),
        writer,
        closer: conn.closer,
    })
}

fn random_key() -> Result<String> {
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).map_err(|e| Error::Protocol(format!("random key: {e}")))?;
    Ok(STANDARD.encode(raw))
}

/// Reads the response head up to the blank line, leaving the rest buffered.
fn read_head<R: BufRead>(reader: &mut R) -> Result<String> {
    let mut head = Vec::new();
    loop {
        let start = head.len();
        let n = reader
            .read_until(b'\n', &mut head)
            .map_err(|e| match e.kind() {
                ErrorKind::TimedOut | ErrorKind::WouldBlock => Error::TimedOut("HTTP upgrade"),
                _ => Error::Io(e),
            })?;
        if n == 0 {
            return Err(Error::Handshake("connection closed during upgrade".into()));
        }
        if head.len() > MAX_HEADER_BYTES {
            return Err(Error::Handshake("response head too large".into()));
        }
        if &head[start..] == b"\r\n" || &head[start..] == b"\n" {
            return Ok(String::from_utf8_lossy(&head).into_owned());
        }
    }
}

/// Validates status 101, the accept hash, and the chosen subprotocol.
fn check_response(head: &str, key: &str, subprotocol: &str) -> Result<()> {
    let mut lines = head.lines();
    let status = lines.next().unwrap_or_default();
    if status.split_whitespace().nth(1) != Some("101") {
        return Err(Error::Handshake(format!("unexpected status: {status}")));
    }
    let mut accept = None;
    let mut proto = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "sec-websocket-accept" => accept = Some(value.trim().to_owned()),
            "sec-websocket-protocol" => proto = Some(value.trim().to_owned()),
            _ => {}
        }
    }
    if accept.as_deref() != Some(expected_accept(key).as_str()) {
        return Err(Error::Handshake("bad Sec-WebSocket-Accept".into()));
    }
    if proto.as_deref() != Some(subprotocol) {
        return Err(Error::Handshake(format!(
            "server chose subprotocol {proto:?}, wanted {subprotocol}"
        )));
    }
    Ok(())
}

/// 401 or 403: the server (or Tailscale) doesn't let this caller in.
fn refused_status(head: &str) -> Option<u16> {
    let status = head.split_whitespace().nth(1)?.parse().ok()?;
    matches!(status, 401 | 403).then_some(status)
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (n, v) = line.split_once(':')?;
        n.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

/// Best effort: the `error` text of a `{"error": "..."}` body, else the
/// body itself (bounded by `Content-Length` and [`MAX_ERROR_BODY`]).
fn read_error_body<R: Read>(head: &str, reader: &mut R) -> String {
    let len = header(head, "content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(MAX_ERROR_BODY);
    let mut body = vec![0u8; len];
    if reader.read_exact(&mut body).is_err() {
        return String::new();
    }
    let text = String::from_utf8_lossy(&body);
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| text.trim().to_owned())
}

fn expected_accept(key: &str) -> String {
    let mut sha = sha1_smol::Sha1::new();
    sha.update(key.as_bytes());
    sha.update(GUID.as_bytes());
    STANDARD.encode(sha.digest().bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Public sample key from RFC 6455 section 1.3 (not a secret).
    const RFC_KEY: &str = "dGhlIHNhbXBsZSBub25jZQ=="; // gitleaks:allow

    #[test]
    fn accept_matches_rfc_example() {
        // RFC 6455 section 1.3.
        assert_eq!(expected_accept(RFC_KEY), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[test]
    fn head_keeps_trailing_bytes_buffered() {
        let wire = b"HTTP/1.1 101 Switching Protocols\r\nA: b\r\n\r\n\x81\x00";
        let mut r = BufReader::new(&wire[..]);
        let head = read_head(&mut r).unwrap();
        assert!(head.ends_with("A: b\r\n\r\n"));
        let mut rest = Vec::new();
        r.read_to_end(&mut rest).unwrap();
        assert_eq!(rest, b"\x81\x00");
    }

    #[test]
    fn forbidden_reads_the_error_text() {
        let head = "HTTP/1.1 403 Forbidden\r\nContent-Length: 27\r\n\r\n";
        assert_eq!(refused_status(head), Some(403));
        let mut body = &br#"{"error": "not in tailnet"}"#[..];
        assert_eq!(read_error_body(head, &mut body), "not in tailnet");
        let head = "HTTP/1.1 401 Unauthorized\r\ncontent-length: 4\r\n\r\n";
        assert_eq!(read_error_body(head, &mut &b"nope"[..]), "nope");
        assert_eq!(refused_status("HTTP/1.1 101 Switching\r\n\r\n"), None);
    }

    #[test]
    fn response_checks() {
        let key = RFC_KEY;
        let ok = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\
                  Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n\
                  Sec-WebSocket-Protocol: rex.control.v1\r\n\r\n";
        assert!(check_response(ok, key, "rex.control.v1").is_ok());
        assert!(check_response(ok, key, "rex.data.terminal.v1").is_err());
        let forbidden = "HTTP/1.1 403 Forbidden\r\n\r\n";
        assert!(matches!(
            check_response(forbidden, key, "rex.control.v1"),
            Err(Error::Handshake(_))
        ));
    }
}
