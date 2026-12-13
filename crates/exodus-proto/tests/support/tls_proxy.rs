//! A TLS front for tests: terminates TLS with a certificate from a throwaway
//! CA (rcgen) on 127.0.0.1 and either forwards each connection to an
//! isolated server's Unix socket or answers with a canned HTTP response.
//! Rex has no TLS listener of its own (remote access goes through
//! Tailscale), so this stands in for `https://rex.example.ts.net`.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use exodus_proto::Endpoint;
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// Poll interval while pumping bytes both ways.
const POLL: Duration = Duration::from_millis(2);
/// Time the server gets to see a cut before the client does.
const SERVER_NOTICES: Duration = Duration::from_millis(100);

/// Where accepted connections go.
#[derive(Clone)]
pub enum Upstream {
    /// Forward the decrypted bytes to this Unix socket.
    Unix(PathBuf),
    /// Read the request head, send this response, close.
    Respond(&'static str),
}

pub struct TlsProxy {
    /// `https://localhost:<port>`.
    pub url: String,
    /// DER of the CA that signed the proxy's certificate.
    pub ca_der: Vec<u8>,
    links: Arc<Mutex<Vec<Arc<Link>>>>,
}

/// One accepted connection: the client side and, once open, the server side.
struct Link {
    tcp: TcpStream,
    upstream: Mutex<Option<UnixStream>>,
}

impl TlsProxy {
    pub fn start(upstream: Upstream) -> Self {
        let (config, ca_der) = server_config();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let links = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&links);
        std::thread::spawn(move || {
            for tcp in listener.incoming() {
                let Ok(tcp) = tcp else { return };
                let link = Arc::new(Link {
                    tcp: tcp.try_clone().unwrap(),
                    upstream: Mutex::new(None),
                });
                seen.lock().unwrap().push(Arc::clone(&link));
                let (config, upstream) = (Arc::clone(&config), upstream.clone());
                std::thread::spawn(move || serve(tcp, config, upstream, &link));
            }
        });
        Self {
            url: format!("https://localhost:{port}"),
            ca_der,
            links,
        }
    }

    /// Endpoint that trusts the test CA.
    pub fn endpoint(&self) -> Endpoint {
        Endpoint::HttpsWithCa {
            url: self.url.clone(),
            ca_der: self.ca_der.clone(),
        }
    }

    /// Cuts every connection accepted so far except the first `keep`, with
    /// no TLS or WebSocket close. The server side goes first and the client
    /// side a moment later: rex 1.0.1 refuses a resume (REJECT Unavailable)
    /// that arrives before it has seen the old connection drop.
    pub fn cut(&self, keep: usize) {
        let links: Vec<_> = self
            .links
            .lock()
            .unwrap()
            .iter()
            .skip(keep)
            .cloned()
            .collect();
        for link in &links {
            if let Some(up) = link.upstream.lock().unwrap().as_ref() {
                let _ = up.shutdown(Shutdown::Both);
            }
        }
        std::thread::sleep(SERVER_NOTICES);
        for link in &links {
            let _ = link.tcp.shutdown(Shutdown::Both);
        }
    }

    /// Number of connections accepted so far.
    pub fn accepted(&self) -> usize {
        self.links.lock().unwrap().len()
    }
}

/// A CA and a `localhost` certificate signed by it.
fn server_config() -> (Arc<ServerConfig>, Vec<u8>) {
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = CertifiedIssuer::self_signed(ca_params, KeyPair::generate().unwrap()).unwrap();
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec!["localhost".to_owned()])
        .unwrap()
        .signed_by(&leaf_key, &ca)
        .unwrap();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der()));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![leaf.der().clone()], key)
        .unwrap();
    (Arc::new(config), ca.der().to_vec())
}

fn serve(tcp: TcpStream, config: Arc<ServerConfig>, upstream: Upstream, link: &Link) {
    tcp.set_read_timeout(Some(POLL)).unwrap();
    let conn = ServerConnection::new(config).unwrap();
    let mut tls = StreamOwned::new(conn, tcp);
    match upstream {
        Upstream::Unix(path) => {
            let Ok(unix) = UnixStream::connect(path) else {
                return;
            };
            unix.set_read_timeout(Some(POLL)).unwrap();
            *link.upstream.lock().unwrap() = Some(unix.try_clone().unwrap());
            pump(&mut tls, unix);
        }
        Upstream::Respond(response) => respond(&mut tls, response),
    }
}

/// Moves bytes both ways until either side closes.
fn pump(tls: &mut StreamOwned<ServerConnection, TcpStream>, mut unix: UnixStream) {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let up = match step(tls, &mut buf) {
            Step::Data(n) => unix.write_all(&buf[..n]).is_ok(),
            Step::Idle => true,
            Step::Closed => false,
        };
        let down = match step(&mut unix, &mut buf) {
            Step::Data(n) => tls.write_all(&buf[..n]).and_then(|()| tls.flush()).is_ok(),
            Step::Idle => true,
            Step::Closed => false,
        };
        if !(up && down) {
            break;
        }
    }
    let _ = unix.shutdown(Shutdown::Both);
    let _ = tls.sock.shutdown(Shutdown::Both);
}

enum Step {
    Data(usize),
    Idle,
    Closed,
}

fn step(r: &mut impl Read, buf: &mut [u8]) -> Step {
    match r.read(buf) {
        Ok(0) => Step::Closed,
        Ok(n) => Step::Data(n),
        Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => Step::Idle,
        Err(_) => Step::Closed,
    }
}

fn respond(tls: &mut StreamOwned<ServerConnection, TcpStream>, response: &str) {
    let mut head = Vec::new();
    let mut buf = [0u8; 4096];
    while !head.ends_with(b"\r\n\r\n") {
        match step(tls, &mut buf) {
            Step::Data(n) => head.extend_from_slice(&buf[..n]),
            Step::Idle => {}
            Step::Closed => return,
        }
    }
    let _ = tls.write_all(response.as_bytes());
    let _ = tls.flush();
    tls.conn.send_close_notify();
    let _ = tls.flush();
}
