//! RFC 6455 framing, client side, no extensions (Rex works uncompressed).

use std::io::{Read, Write};

use crate::error::{Error, Result};

const OP_CONT: u8 = 0x0;
const MAX_CONTROL_PAYLOAD: usize = 125;
/// Text frame opcode.
pub const OP_TEXT: u8 = 0x1;
/// Binary frame opcode.
pub const OP_BINARY: u8 = 0x2;
/// Close frame opcode.
pub const OP_CLOSE: u8 = 0x8;
/// Ping frame opcode.
pub const OP_PING: u8 = 0x9;
/// Pong frame opcode.
pub const OP_PONG: u8 = 0xA;

/// One complete message from the server.
#[derive(Debug, PartialEq, Eq)]
pub enum Message {
    /// UTF-8 text message.
    Text(String),
    /// Binary message.
    Binary(Vec<u8>),
    /// Ping; the caller must answer with a pong carrying the same payload.
    Ping(Vec<u8>),
    /// Close frame with status and reason (1005 when no status was sent).
    Close(u16, String),
}

/// Encodes one masked client frame (FIN set).
pub fn encode(opcode: u8, payload: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 14);
    out.push(0x80 | opcode);
    let n = payload.len();
    if n < 126 {
        out.push(0x80 | n as u8);
    } else if let Ok(n16) = u16::try_from(n) {
        out.push(0x80 | 126);
        out.extend_from_slice(&n16.to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(n as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    out.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    out
}

/// Writes one masked frame with a fresh random mask.
pub fn write_frame(w: &mut dyn Write, opcode: u8, payload: &[u8]) -> Result<()> {
    let mut mask = [0u8; 4];
    getrandom::fill(&mut mask).map_err(|e| Error::Protocol(format!("random mask: {e}")))?;
    w.write_all(&encode(opcode, payload, mask))?;
    w.flush()?;
    Ok(())
}

/// Reads whole messages, joining fragments.
pub struct FrameReader<R> {
    inner: R,
    max_message: usize,
    /// Fragments of the message being assembled; survives control frames.
    buf: Vec<u8>,
    first_op: Option<u8>,
}

struct Header {
    fin: bool,
    opcode: u8,
    len: usize,
    mask: Option<[u8; 4]>,
}

impl<R: Read> FrameReader<R> {
    /// Wraps a reader; messages above `max_message` bytes are a protocol error.
    pub fn new(inner: R, max_message: usize) -> Self {
        Self {
            inner,
            max_message,
            buf: Vec::new(),
            first_op: None,
        }
    }

    /// Reads the next complete message.
    ///
    /// Control frames may arrive between the fragments of a data message
    /// (RFC 6455 section 5.4); the partial message is kept for the next call.
    pub fn read_message(&mut self) -> Result<Message> {
        loop {
            let h = self.read_header()?;
            let mut payload = vec![0u8; h.len];
            self.inner.read_exact(&mut payload)?;
            if let Some(mask) = h.mask {
                payload
                    .iter_mut()
                    .enumerate()
                    .for_each(|(i, b)| *b ^= mask[i % 4]);
            }
            if h.opcode >= OP_CLOSE {
                if !h.fin || h.len > MAX_CONTROL_PAYLOAD {
                    return Err(Error::Protocol("invalid control frame".into()));
                }
                match h.opcode {
                    OP_PING => return Ok(Message::Ping(payload)),
                    OP_CLOSE => return Ok(parse_close(&payload)),
                    _ => continue,
                }
            }
            if let Some(msg) = self.push_fragment(h.opcode, h.fin, &payload)? {
                return Ok(msg);
            }
        }
    }

    fn push_fragment(&mut self, opcode: u8, fin: bool, payload: &[u8]) -> Result<Option<Message>> {
        match (opcode, self.first_op) {
            (OP_CONT, None) => {
                return Err(Error::Protocol("continuation without start".into()));
            }
            (OP_CONT, Some(_)) => {}
            (op, Some(_)) => {
                return Err(Error::Protocol(format!("opcode {op} inside fragments")));
            }
            (op, None) => self.first_op = Some(op),
        }
        if self.buf.len() + payload.len() > self.max_message {
            return Err(Error::Protocol("message exceeds size limit".into()));
        }
        self.buf.extend_from_slice(payload);
        if !fin {
            return Ok(None);
        }
        let op = self.first_op.take().unwrap_or(OP_BINARY);
        finish(op, std::mem::take(&mut self.buf)).map(Some)
    }

    fn read_header(&mut self) -> Result<Header> {
        let mut b = [0u8; 2];
        self.inner.read_exact(&mut b)?;
        if b[0] & 0x70 != 0 {
            return Err(Error::Protocol(
                "RSV bits set (compression not negotiated)".into(),
            ));
        }
        let len = match b[1] & 0x7F {
            126 => {
                let mut x = [0u8; 2];
                self.inner.read_exact(&mut x)?;
                usize::from(u16::from_be_bytes(x))
            }
            127 => {
                let mut x = [0u8; 8];
                self.inner.read_exact(&mut x)?;
                usize::try_from(u64::from_be_bytes(x))
                    .map_err(|_| Error::Protocol("frame too large".into()))?
            }
            n => usize::from(n),
        };
        if len > self.max_message {
            return Err(Error::Protocol("frame exceeds size limit".into()));
        }
        let mask = if b[1] & 0x80 != 0 {
            let mut m = [0u8; 4];
            self.inner.read_exact(&mut m)?;
            Some(m)
        } else {
            None
        };
        Ok(Header {
            fin: b[0] & 0x80 != 0,
            opcode: b[0] & 0x0F,
            len,
            mask,
        })
    }
}

fn finish(opcode: u8, buf: Vec<u8>) -> Result<Message> {
    match opcode {
        OP_TEXT => String::from_utf8(buf)
            .map(Message::Text)
            .map_err(|_| Error::Protocol("text message is not UTF-8".into())),
        OP_BINARY => Ok(Message::Binary(buf)),
        op => Err(Error::Protocol(format!("unknown opcode {op}"))),
    }
}

fn parse_close(payload: &[u8]) -> Message {
    if payload.len() < 2 {
        return Message::Close(1005, String::new());
    }
    let code = u16::from_be_bytes([payload[0], payload[1]]);
    Message::Close(code, String::from_utf8_lossy(&payload[2..]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server_frame(fin: bool, op: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![if fin { 0x80 } else { 0 } | op];
        if payload.len() < 126 {
            out.push(payload.len() as u8);
        } else {
            out.push(126);
            out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        }
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn encode_masks_and_sizes() {
        let f = encode(OP_TEXT, b"abc", [1, 2, 3, 4]);
        assert_eq!(
            f,
            vec![0x81, 0x83, 1, 2, 3, 4, b'a' ^ 1, b'b' ^ 2, b'c' ^ 3]
        );
        let big = encode(OP_BINARY, &[0u8; 300], [0; 4]);
        assert_eq!(&big[..4], &[0x82, 0x80 | 126, 1, 44]);
        let huge = encode(OP_BINARY, &vec![0u8; 70_000], [0; 4]);
        assert_eq!(huge[1], 0x80 | 127);
    }

    #[test]
    fn joins_fragments_and_reports_ping_and_close() {
        let mut wire = server_frame(false, OP_TEXT, b"he");
        wire.extend(server_frame(true, OP_CONT, b"llo"));
        wire.extend(server_frame(true, OP_PING, b"p"));
        wire.extend(server_frame(true, OP_BINARY, &[7u8; 200]));
        let mut close = 4000u16.to_be_bytes().to_vec();
        close.extend_from_slice(b"block closed");
        wire.extend(server_frame(true, OP_CLOSE, &close));
        let mut r = FrameReader::new(wire.as_slice(), 1 << 20);
        assert_eq!(r.read_message().unwrap(), Message::Text("hello".into()));
        assert_eq!(r.read_message().unwrap(), Message::Ping(b"p".to_vec()));
        assert_eq!(r.read_message().unwrap(), Message::Binary(vec![7u8; 200]));
        assert_eq!(
            r.read_message().unwrap(),
            Message::Close(4000, "block closed".into())
        );
        assert!(matches!(r.read_message(), Err(Error::Io(_))));
    }

    #[test]
    fn ping_between_fragments_keeps_the_partial_message() {
        let mut wire = server_frame(false, OP_TEXT, b"he");
        wire.extend(server_frame(true, OP_PING, b"x"));
        wire.extend(server_frame(true, OP_CONT, b"llo"));
        let mut r = FrameReader::new(wire.as_slice(), 1 << 20);
        assert_eq!(r.read_message().unwrap(), Message::Ping(b"x".to_vec()));
        assert_eq!(r.read_message().unwrap(), Message::Text("hello".into()));
    }

    #[test]
    fn rejects_bad_control_frames() {
        let wire = server_frame(false, OP_PING, b"x");
        let mut r = FrameReader::new(wire.as_slice(), 1 << 20);
        assert!(matches!(r.read_message(), Err(Error::Protocol(_))));
        let wire = server_frame(true, OP_PING, &[0u8; 126]);
        let mut r = FrameReader::new(wire.as_slice(), 1 << 20);
        assert!(matches!(r.read_message(), Err(Error::Protocol(_))));
        let wire = server_frame(true, OP_PONG, &[0u8; 126]);
        let mut r = FrameReader::new(wire.as_slice(), 1 << 20);
        assert!(matches!(r.read_message(), Err(Error::Protocol(_))));
    }

    #[test]
    fn rejects_compressed_and_oversized() {
        let wire = vec![0xC1, 0x01, b'x'];
        let mut r = FrameReader::new(wire.as_slice(), 1 << 20);
        assert!(matches!(r.read_message(), Err(Error::Protocol(_))));
        let wire = server_frame(true, OP_BINARY, &[0u8; 200]);
        let mut r = FrameReader::new(wire.as_slice(), 100);
        assert!(matches!(r.read_message(), Err(Error::Protocol(_))));
    }
}
