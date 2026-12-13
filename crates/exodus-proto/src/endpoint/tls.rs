//! HTTPS transport: TCP + TLS (rustls), split into independent halves.
//!
//! The certificate is checked against the Mozilla roots shipped in
//! `webpki-roots` (Tailscale's `*.ts.net` certificates come from Let's
//! Encrypt), or against one CA given by the caller.
//!
//! One TLS session can't be read and written by two threads at once, so the
//! session sits behind a mutex that is only held for in-memory work: the
//! reader waits for ciphertext on the socket *without* the lock and takes it
//! just to decrypt, and the writer takes it to encrypt and send. A key press
//! therefore never waits behind a blocked read.
//!
//! Timeouts: connecting, the TLS handshake and the HTTP upgrade each get
//! [`HANDSHAKE_TIMEOUT`]. Once the first plaintext arrives, a read fails only
//! after [`IDLE_TIMEOUT`] of total silence (the server pings every 120 s), so
//! a dead network turns into a normal disconnect and the usual reconnect.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore};

use super::url::{self, RemoteAddr};
use super::{Closer, Conn, Connector, WRITE_TIMEOUT};
use crate::error::{Error, Result};

/// Limit for each of: TCP connect, TLS handshake, HTTP upgrade.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
/// Silence after which an open connection counts as dead (2.5 server pings).
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(300);
/// Ciphertext read from the socket at a time.
const READ_CHUNK: usize = 16 * 1024;

/// Opens TLS connections to one `https://` server.
pub struct HttpsConnector {
    url: String,
    /// `Host` header; the raw URL when it doesn't parse (`open` then fails).
    authority: String,
    /// Trust only this CA (DER) instead of the built-in roots.
    ca_der: Option<Vec<u8>>,
}

impl HttpsConnector {
    /// Builds a connector; an invalid URL is reported by [`Connector::open`].
    pub fn new(url: &str, ca_der: Option<Vec<u8>>) -> Self {
        let authority = url::parse(url).map_or_else(|_| url.to_owned(), |a| a.authority);
        Self {
            url: url.to_owned(),
            authority,
            ca_der,
        }
    }

    fn config(&self) -> Result<Arc<ClientConfig>> {
        match &self.ca_der {
            Some(der) => {
                let mut roots = RootCertStore::empty();
                roots
                    .add(CertificateDer::from(der.clone()))
                    .map_err(tls_err)?;
                build_config(roots)
            }
            None => system_config(),
        }
    }
}

impl Connector for HttpsConnector {
    fn open(&self) -> Result<Conn> {
        let addr = url::parse(&self.url)?;
        let config = self.config()?;
        let name = ServerName::try_from(addr.host.clone())
            .map_err(|e| Error::InvalidUrl(format!("{}: {e}", self.url)))?;
        let mut tcp = connect_tcp(&addr)?;
        let mut tls = ClientConnection::new(config, name).map_err(tls_err)?;
        handshake(&mut tls, &mut tcp)?;
        split(tls, tcp)
    }

    fn host(&self) -> &str {
        &self.authority
    }
}

fn tls_err(e: impl std::fmt::Display) -> Error {
    Error::Tls(e.to_string())
}

/// Built-in roots, built once per process.
fn system_config() -> Result<Arc<ClientConfig>> {
    static CONFIG: OnceLock<std::result::Result<Arc<ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            build_config(roots).map_err(|e| e.to_string())
        })
        .clone()
        .map_err(Error::Tls)
}

fn build_config(roots: RootCertStore) -> Result<Arc<ClientConfig>> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(tls_err)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    // The WebSocket upgrade needs HTTP/1.1, never h2.
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Resolves and connects, trying each address in turn.
fn connect_tcp(addr: &RemoteAddr) -> Result<TcpStream> {
    let dns = |source| Error::Dns {
        host: addr.host.clone(),
        source,
    };
    let addrs: Vec<SocketAddr> = (addr.host.as_str(), addr.port)
        .to_socket_addrs()
        .map_err(dns)?
        .collect();
    if addrs.is_empty() {
        return Err(dns(io::Error::new(io::ErrorKind::NotFound, "no address")));
    }
    let mut last = None;
    for sa in addrs {
        match TcpStream::connect_timeout(&sa, HANDSHAKE_TIMEOUT) {
            Ok(tcp) => return configure(tcp),
            Err(e) => last = Some(e),
        }
    }
    Err(match last {
        Some(e) if e.kind() == io::ErrorKind::ConnectionRefused => {
            Error::Refused(addr.authority.clone())
        }
        Some(e) if is_timeout(&e) => Error::TimedOut("connect"),
        Some(e) => Error::Io(e),
        None => Error::Refused(addr.authority.clone()),
    })
}

fn configure(tcp: TcpStream) -> Result<TcpStream> {
    // Keys are tiny writes: send them now, not after Nagle's delay.
    tcp.set_nodelay(true)?;
    tcp.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
    tcp.set_write_timeout(Some(WRITE_TIMEOUT))?;
    Ok(tcp)
}

fn is_timeout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

/// Runs the TLS handshake to the end (including our last flight).
fn handshake(tls: &mut ClientConnection, tcp: &mut TcpStream) -> Result<()> {
    let map = |e: io::Error| match e.get_ref().and_then(|i| i.downcast_ref::<rustls::Error>()) {
        Some(tls_error) => Error::Tls(tls_error.to_string()),
        None if is_timeout(&e) => Error::TimedOut("TLS handshake"),
        None => Error::Io(e),
    };
    while tls.is_handshaking() {
        tls.complete_io(tcp).map_err(map)?;
    }
    while tls.wants_write() {
        tls.write_tls(tcp).map_err(map)?;
    }
    Ok(())
}

/// The TLS session plus the socket used to send its records.
struct Session {
    tls: ClientConnection,
    sock: TcpStream,
}

impl Session {
    /// Sends every pending TLS record.
    fn send_pending(&mut self) -> io::Result<()> {
        while self.tls.wants_write() {
            self.tls.write_tls(&mut self.sock)?;
        }
        Ok(())
    }
}

type Shared = Arc<Mutex<Session>>;

fn lock(s: &Shared) -> MutexGuard<'_, Session> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

fn split(tls: ClientConnection, tcp: TcpStream) -> Result<Conn> {
    let closer_sock = tcp.try_clone()?;
    let session = Arc::new(Mutex::new(Session {
        tls,
        sock: tcp.try_clone()?,
    }));
    let reader = TlsReader {
        session: Arc::clone(&session),
        sock: tcp,
        pending: Vec::new(),
        pos: 0,
        active: false,
        eof: false,
    };
    Ok(Conn {
        reader: Box::new(reader),
        writer: Box::new(TlsWriter { session }),
        closer: Closer::new(move || {
            // Already-closed sockets return an error; nothing to do then.
            let _ = closer_sock.shutdown(Shutdown::Both);
        }),
    })
}

/// Read half: waits on the socket without the lock.
struct TlsReader {
    session: Shared,
    sock: TcpStream,
    /// Ciphertext read but not yet taken by rustls.
    pending: Vec<u8>,
    pos: usize,
    /// First plaintext seen: switch to the idle timeout.
    active: bool,
    eof: bool,
}

impl TlsReader {
    /// Plaintext rustls already has, or `None` when it needs more ciphertext.
    fn take_plaintext(&mut self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let read = lock(&self.session).tls.reader().read(buf);
        match read {
            Ok(n) => {
                if n > 0 && !self.active {
                    self.active = true;
                    self.sock.set_read_timeout(Some(IDLE_TIMEOUT))?;
                }
                Ok(Some(n))
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Reads ciphertext from the socket (no lock held while blocked).
    fn fill(&mut self) -> io::Result<()> {
        let mut chunk = [0u8; READ_CHUNK];
        let n = match self.sock.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if is_timeout(&e) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "server went silent",
                ));
            }
            Err(e) => return Err(e),
        };
        self.eof = n == 0;
        self.pending.extend_from_slice(&chunk[..n]);
        Ok(())
    }

    /// Hands buffered ciphertext (or the end of stream) to rustls.
    fn feed(&mut self) -> io::Result<()> {
        let mut session = lock(&self.session);
        let mut rest = &self.pending[self.pos..];
        let taken = session.tls.read_tls(&mut rest)?;
        self.pos += taken;
        if self.pos == self.pending.len() {
            self.pending.clear();
            self.pos = 0;
        }
        session
            .tls
            .process_new_packets()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        // Key updates and alerts need an answer.
        session.send_pending()
    }
}

impl Read for TlsReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(n) = self.take_plaintext(buf)? {
                return Ok(n);
            }
            if self.eof && self.pending.is_empty() {
                // The peer closed without close_notify (rustls reports that
                // as an error once it has seen the end of stream).
                return Ok(0);
            }
            if self.pending.is_empty() {
                self.fill()?;
            }
            self.feed()?;
        }
    }
}

/// Write half: encrypts and sends under the lock.
struct TlsWriter {
    session: Shared,
}

impl Write for TlsWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut session = lock(&self.session);
        let n = session.tls.writer().write(buf)?;
        session.send_pending()?;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut session = lock(&self.session);
        session.send_pending()?;
        session.sock.flush()
    }
}
