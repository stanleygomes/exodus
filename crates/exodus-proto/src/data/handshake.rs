//! Binary handshake of `/api/data` (all integers little-endian).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::error::{Error, RejectReason, Result};

const HELLO: u8 = 0x01;
const RESUME: u8 = 0x02;
const WELCOME: u8 = 0x81;
const REJECT: u8 = 0x82;
const WELCOME_LEN: usize = 32;

/// Parsed WELCOME.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DataWelcome {
    /// Token for the next RESUME (secret).
    pub token: [u8; 16],
    /// How long the server keeps the stream for a resume, in ms.
    pub grace_ms: u32,
    /// Channel nonce that tags Rex's in-band messages (never zero).
    pub nonce: u64,
}

impl std::fmt::Debug for DataWelcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DataWelcome")
            .field("grace_ms", &self.grace_ms)
            .finish_non_exhaustive()
    }
}

/// HELLO: `0x01` + 16 ticket bytes (ticket is 22 base64url chars).
pub fn hello(ticket_b64: &str) -> Result<Vec<u8>> {
    let raw = URL_SAFE_NO_PAD
        .decode(ticket_b64.trim_end_matches('='))
        .map_err(|e| Error::Protocol(format!("bad ticket: {e}")))?;
    if raw.len() != 16 {
        return Err(Error::Protocol(format!("ticket has {} bytes", raw.len())));
    }
    let mut out = vec![HELLO];
    out.extend_from_slice(&raw);
    Ok(out)
}

/// RESUME: `0x02` + token + u64 bytes consumed.
pub fn resume(token: &[u8; 16], consumed: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(25);
    out.push(RESUME);
    out.extend_from_slice(token);
    out.extend_from_slice(&consumed.to_le_bytes());
    out
}

/// Parses the server's answer: WELCOME or REJECT.
pub fn parse_answer(msg: &[u8]) -> Result<DataWelcome> {
    match msg.first() {
        Some(&WELCOME) if msg.len() == WELCOME_LEN => {
            let mut token = [0u8; 16];
            token.copy_from_slice(&msg[1..17]);
            let grace_ms = u32::from_le_bytes([msg[20], msg[21], msg[22], msg[23]]);
            let mut n = [0u8; 8];
            n.copy_from_slice(&msg[24..32]);
            let nonce = u64::from_le_bytes(n);
            if nonce == 0 {
                return Err(Error::Protocol("zero channel nonce".into()));
            }
            Ok(DataWelcome {
                token,
                grace_ms,
                nonce,
            })
        }
        Some(&REJECT) if msg.len() >= 2 => Err(Error::Rejected(RejectReason::from(msg[1]))),
        _ => Err(Error::Protocol(format!(
            "bad data handshake answer ({} bytes)",
            msg.len()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_decodes_ticket() {
        let h = hello("ABAq2eiUNlcZ1MRvsTg69A").unwrap();
        assert_eq!(h.len(), 17);
        assert_eq!(h[0], 1);
        assert!(hello("short").is_err());
    }

    #[test]
    fn resume_layout() {
        let r = resume(&[9; 16], 0x0102);
        assert_eq!(r.len(), 25);
        assert_eq!(r[0], 2);
        assert_eq!(&r[17..19], &[0x02, 0x01]);
    }

    #[test]
    fn reject_reason() {
        assert!(matches!(
            parse_answer(&[0x82, 0x02]),
            Err(Error::Rejected(RejectReason::AlreadyConnected))
        ));
        assert!(parse_answer(&[0x81, 0]).is_err());
    }
}
