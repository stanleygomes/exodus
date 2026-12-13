//! Where a Rex server lives and how to open a byte stream to it.
//!
//! Local servers are reached over a Unix socket. Remote servers (Tailscale
//! HTTPS, such as `https://rex.example.ts.net`) use TLS over TCP through the
//! same [`Connector`] trait, so the WebSocket and protocol layers above, and
//! reconnection with byte-exact resume, are shared.

mod tls;
mod url;

use std::io::{Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use crate::error::Result;
use tls::HttpsConnector;

pub use tls::{HANDSHAKE_TIMEOUT, IDLE_TIMEOUT};

/// Longest a write may block before the connection is considered dead.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Address of a Rex server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Endpoint {
    /// HTTP over a local Unix socket.
    Unix(PathBuf),
    /// HTTPS URL, such as `https://rex.example.ts.net` or
    /// `https://host:port`. The certificate must chain to a public root.
    Https(String),
    /// HTTPS URL whose certificate must chain to this one CA (DER) instead of
    /// the public roots: a private CA, or a test CA.
    HttpsWithCa {
        /// Server URL, as in [`Endpoint::Https`].
        url: String,
        /// DER bytes of the trusted CA certificate.
        ca_der: Vec<u8>,
    },
}

impl Endpoint {
    /// The default local socket: `$XDG_RUNTIME_DIR/rex/server.sock`.
    ///
    /// Returns `None` when `XDG_RUNTIME_DIR` is unset.
    pub fn default_local() -> Option<Self> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")?;
        Some(Self::Unix(PathBuf::from(dir).join("rex/server.sock")))
    }

    /// Builds the connector that opens byte streams to this endpoint.
    pub fn connector(&self) -> Arc<dyn Connector> {
        match self {
            Self::Unix(path) => Arc::new(UnixConnector { path: path.clone() }),
            Self::Https(url) => Arc::new(HttpsConnector::new(url, None)),
            Self::HttpsWithCa { url, ca_der } => {
                Arc::new(HttpsConnector::new(url, Some(ca_der.clone())))
            }
        }
    }
}

/// An open byte stream, split so that reading and writing never block each
/// other (input must not wait behind bulk output).
pub struct Conn {
    /// Read half.
    pub reader: Box<dyn Read + Send>,
    /// Write half.
    pub writer: Box<dyn Write + Send>,
    /// Closes both halves at once; unblocks a thread stuck in `read`.
    pub closer: Closer,
}

/// Shuts a connection down from any thread.
#[derive(Clone)]
pub struct Closer(Arc<dyn Fn() + Send + Sync>);

impl Closer {
    /// Wraps a shutdown function.
    pub fn new(f: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    /// Shuts the connection down. Calling it twice is harmless.
    pub fn close(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for Closer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Closer")
    }
}

/// Opens new byte streams to one server. Used again for every reconnect.
pub trait Connector: Send + Sync {
    /// Opens a fresh connection.
    fn open(&self) -> Result<Conn>;
    /// Value for the HTTP `Host` header.
    fn host(&self) -> &str;
}

struct UnixConnector {
    path: PathBuf,
}

impl Connector for UnixConnector {
    fn open(&self) -> Result<Conn> {
        let stream = UnixStream::connect(&self.path)?;
        let writer = stream.try_clone()?;
        // A peer that stops reading must not block a writer forever (the
        // timeout is per socket, so it covers the reader's clone too).
        writer.set_write_timeout(Some(WRITE_TIMEOUT))?;
        let closer_handle = stream.try_clone()?;
        Ok(Conn {
            reader: Box::new(stream),
            writer: Box::new(writer),
            closer: Closer::new(move || {
                // Already-closed sockets return an error; nothing to do then.
                let _ = closer_handle.shutdown(Shutdown::Both);
            }),
        })
    }

    fn host(&self) -> &str {
        // Any Host works on the Unix socket.
        "rex"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    #[test]
    fn https_host_header_and_bad_url() {
        let c = Endpoint::Https("https://rex.example.ts.net/".into()).connector();
        assert_eq!(c.host(), "rex.example.ts.net");
        let c = Endpoint::Https("https://h:8443".into()).connector();
        assert_eq!(c.host(), "h:8443");
        let c = Endpoint::Https("rex.example.ts.net".into()).connector();
        assert!(matches!(c.open(), Err(Error::InvalidUrl(_))));
    }

    #[test]
    fn missing_socket_is_io_error() {
        let c = Endpoint::Unix("/nonexistent/exodus/rex.sock".into()).connector();
        assert!(matches!(c.open(), Err(Error::Io(_))));
    }
}
