//! Errors of the protocol crate.

use std::io;

/// Everything that can go wrong talking to a Rex server.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Socket or other I/O failure.
    #[error("I/O: {0}")]
    Io(#[from] io::Error),
    /// The server address is not a URL this client can use.
    #[error("invalid server address: {0}")]
    InvalidUrl(String),
    /// The server's host name could not be resolved.
    #[error("cannot resolve {host}: {source}")]
    Dns {
        /// Host name that failed.
        host: String,
        /// Resolver error.
        source: io::Error,
    },
    /// Nothing accepts connections at the server's address.
    #[error("connection refused by {0}")]
    Refused(String),
    /// A step took too long: connecting, the TLS handshake, the HTTP upgrade,
    /// or reading from a server that went silent.
    #[error("timed out: {0}")]
    TimedOut(&'static str),
    /// The TLS handshake failed, such as an untrusted or mismatched
    /// certificate.
    #[error("TLS: {0}")]
    Tls(String),
    /// The server refused the caller (HTTP 401 or 403), such as a Tailscale
    /// user that its access rules don't allow.
    #[error("not allowed by the server ({status}): {message}")]
    Unauthorized {
        /// HTTP status, 401 or 403.
        status: u16,
        /// The server's `error` text, if it sent one.
        message: String,
    },
    /// Client and server share no API revision (close 1008 before the
    /// welcome). The reason says which side to update.
    #[error("incompatible server version: {0}")]
    Incompatible(String),
    /// The HTTP upgrade to WebSocket failed.
    #[error("WebSocket handshake failed: {0}")]
    Handshake(String),
    /// The peer broke the WebSocket or Rex protocol.
    #[error("protocol error: {0}")]
    Protocol(String),
    /// A JSON message could not be encoded or decoded.
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The server answered a request with an error.
    #[error("{0}")]
    Server(#[from] ServerError),
    /// The server closed the connection with a close frame.
    #[error("connection closed by server ({code}): {reason}")]
    Closed {
        /// WebSocket close status.
        code: u16,
        /// Close reason text.
        reason: String,
    },
    /// The connection is gone (dropped or shut down) and the call cannot finish.
    #[error("connection lost")]
    Disconnected,
    /// The data handshake was refused.
    #[error("data connection rejected: {0:?}")]
    Rejected(RejectReason),
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Error object of a failed control response (`{code, message, status}`).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, serde::Deserialize)]
#[error("{code} ({status}): {message}")]
pub struct ServerError {
    /// Raw code string, such as `not_found`. Branch on [`ServerError::kind`].
    pub code: String,
    /// Human text. Wording changes between releases: never branch on it.
    #[serde(default)]
    pub message: String,
    /// HTTP-like status, used for codes this client doesn't know.
    #[serde(default)]
    pub status: u16,
}

/// Typed view of [`ServerError::code`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Invalid arguments.
    BadRequest,
    /// Something named in the arguments doesn't exist.
    NotFound,
    /// No such method (server older than client).
    MethodNotFound,
    /// No such session.
    SessionNotFound,
    /// Can't run in the current state (e.g. not attached).
    Conflict,
    /// Not supported.
    NotSupported,
    /// The target client refused.
    Refused,
    /// The target client is unavailable.
    ClientUnavailable,
    /// Result or request too large.
    TooLarge,
    /// Method needs a newer API revision.
    RevisionTooLow,
    /// Server-side timeout.
    Timeout,
    /// Anything else, including unknown codes (see `status`).
    Internal,
}

impl ServerError {
    /// Maps the code string; unknown codes fall back to the status class.
    pub fn kind(&self) -> ErrorKind {
        match self.code.as_str() {
            "bad_request" => ErrorKind::BadRequest,
            "not_found" => ErrorKind::NotFound,
            "method_not_found" => ErrorKind::MethodNotFound,
            "session_not_found" => ErrorKind::SessionNotFound,
            "conflict" => ErrorKind::Conflict,
            "not_supported" => ErrorKind::NotSupported,
            "refused" => ErrorKind::Refused,
            "client_unavailable" => ErrorKind::ClientUnavailable,
            "too_large" => ErrorKind::TooLarge,
            "revision_too_low" => ErrorKind::RevisionTooLow,
            "timeout" => ErrorKind::Timeout,
            _ => Self::kind_from_status(self.status),
        }
    }

    fn kind_from_status(status: u16) -> ErrorKind {
        match status {
            400 => ErrorKind::BadRequest,
            403 => ErrorKind::Refused,
            404 => ErrorKind::NotFound,
            409 => ErrorKind::Conflict,
            413 => ErrorKind::TooLarge,
            504 => ErrorKind::Timeout,
            _ => ErrorKind::Internal,
        }
    }
}

/// Reason byte of a data REJECT message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    /// Ticket/token unknown, expired, used or foreign.
    BadTicket,
    /// This client already has a connection to that data source.
    AlreadyConnected,
    /// Stream unavailable (block closed, or resume counted too few bytes).
    Unavailable,
    /// A limit would be passed.
    Limit,
    /// Malformed handshake or resume counted too many bytes.
    Malformed,
    /// Server failure.
    ServerFailed,
    /// Ticket issued for another subprotocol.
    SubprotocolMismatch,
    /// A reason this client doesn't know.
    Other(u8),
}

impl From<u8> for RejectReason {
    fn from(b: u8) -> Self {
        match b {
            1 => Self::BadTicket,
            2 => Self::AlreadyConnected,
            3 => Self::Unavailable,
            4 => Self::Limit,
            5 => Self::Malformed,
            6 => Self::ServerFailed,
            7 => Self::SubprotocolMismatch,
            other => Self::Other(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_code_falls_back_to_status() {
        let e = ServerError {
            code: "brand_new".into(),
            message: String::new(),
            status: 409,
        };
        assert_eq!(e.kind(), ErrorKind::Conflict);
        let e = ServerError {
            code: "not_found".into(),
            message: "block not found".into(),
            status: 404,
        };
        assert_eq!(e.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn reject_reason_from_byte() {
        assert_eq!(RejectReason::from(2), RejectReason::AlreadyConnected);
        assert_eq!(RejectReason::from(42), RejectReason::Other(42));
    }
}
