//! Disposable Rex server per test. Never touches the owner's server: it gets
//! its own socket, state dir and empty config, and is killed on drop. A
//! missing `rex` binary or a server that doesn't come up fails the test.

// Test-only code: failing with panic is the expected behaviour, and clippy's
// `allow-*-in-tests` doesn't cover helper functions.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod fake;
pub mod tls_proxy;

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use exodus_proto::{BlockEvent, BlockId};
use exodus_proto::{
    ClientInfo, Control, ControlEvent, DataEvent, DataStream, Endpoint, Event, SessionEvent,
    SessionId, shell_layout,
};

pub const TIMEOUT: Duration = Duration::from_secs(15);

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct RexServer {
    child: Child,
    dir: PathBuf,
    pub endpoint: Endpoint,
}

impl RexServer {
    pub fn start() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        // Short path: Unix socket paths are limited to ~108 bytes.
        let dir = std::env::temp_dir().join(format!("exodus-proto-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("init.lua"), "").unwrap();
        let sock = dir.join("rex.sock");
        let log = std::fs::File::create(dir.join("server.log")).unwrap();
        let rex = std::env::var("REX_BIN").unwrap_or_else(|_| "rex".into());
        let child = Command::new(&rex)
            .args(["server", "run", "--listen"])
            .arg(format!("unix://{}", sock.display()))
            .arg("--state-dir")
            .arg(dir.join("state"))
            .arg("--config")
            .arg(dir.join("init.lua"))
            .args(["--restore=false", "--exit-empty"])
            .env_remove("REX_BLOCK")
            .env_remove("REX_SESSION")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()
            .unwrap_or_else(|e| panic!("could not run `{rex}` (is Rex installed?): {e}"));
        let mut server = Self {
            child,
            dir,
            endpoint: Endpoint::Unix(sock.clone()),
        };
        server.wait_ready(&sock);
        server
    }

    fn wait_ready(&mut self, sock: &std::path::Path) {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("isolated rex server exited ({status}):\n{}", self.log());
            }
            if std::os::unix::net::UnixStream::connect(sock).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("isolated rex server did not come up:\n{}", self.log());
    }

    /// The server's private directory (socket, state, config).
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("server.log")).unwrap_or_default()
    }

    pub fn control(&self) -> Control {
        let client = ClientInfo {
            name: "exodus-proto-test".into(),
            ..ClientInfo::default()
        };
        Control::connect(&self.endpoint, &client).unwrap()
    }
}

impl Drop for RexServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn block_on<F: std::future::Future>(f: F) -> F::Output {
    pollster::block_on(f)
}

/// Creates a session with one `/bin/sh` terminal (deterministic, no rc files)
/// and attaches to it. Returns session and block.
pub fn sh_session(c: &Control) -> (SessionId, BlockId) {
    let opts = serde_json::json!({ "shell": "/bin/sh", "login": false });
    let created = block_on(c.create_session("test", vec![shell_layout(Some(opts))])).unwrap();
    let block = created.initial_windows[0].block_ids[0].clone();
    block_on(c.attach(&created.session_id)).unwrap();
    (created.session_id, block)
}

pub fn open_stream(c: &Control, session: &SessionId, block: &BlockId) -> DataStream {
    let ticket = block_on(c.data_connect(session, block)).unwrap();
    DataStream::open(c.endpoint(), &ticket).unwrap()
}

/// Next data event, or panic after the timeout.
pub fn next_data(s: &DataStream) -> DataEvent {
    let rx = s.events();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Ok(ev) = rx.try_recv() {
            return ev;
        }
        assert!(Instant::now() < deadline, "no data event in time");
        assert!(
            !rx.is_closed() || !rx.is_empty(),
            "stream ended: {:?}",
            s.end_reason()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Reads output until `needle` shows up; returns all output read.
pub fn read_until(s: &DataStream, needle: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while !contains(&out, needle) {
        if let DataEvent::Output(b) = next_data(s) {
            out.extend_from_slice(&b);
        }
    }
    out
}

/// Reads until the stream is quiet for `quiet`.
pub fn drain_idle(s: &DataStream, quiet: Duration) {
    let rx = s.events();
    let mut last = Instant::now();
    while last.elapsed() < quiet {
        if rx.try_recv().is_ok() {
            last = Instant::now();
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

pub fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Waits for a block event matching `pred`.
pub fn wait_block_event(c: &Control, pred: impl Fn(&BlockEvent) -> bool) -> BlockEvent {
    let rx = c.events();
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        match rx.try_recv() {
            Ok(ControlEvent::Event(msg)) => {
                if let Event::Session {
                    event: SessionEvent::Block { event, .. },
                    ..
                } = msg.event
                    && pred(&event)
                {
                    return event;
                }
            }
            Ok(ControlEvent::Gap(g)) => panic!("unexpected seq gap {g:?}"),
            Ok(ControlEvent::Overflow { dropped }) => panic!("{dropped} events dropped"),
            Ok(ControlEvent::Closed(r)) => panic!("control closed: {r:?}"),
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("block event not seen in time");
}
