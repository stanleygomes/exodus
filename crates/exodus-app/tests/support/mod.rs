//! Rex server descartável por teste (adaptado de
//! `exodus-proto/tests/support`): socket, estado e config próprios, morto
//! no drop. Sem `rex` ou sem server de pé = teste falha, nunca usa o do dono.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use exodus_proto::Endpoint;

pub const TIMEOUT: Duration = Duration::from_secs(15);

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct RexServer {
    child: Child,
    dir: PathBuf,
    pub endpoint: Endpoint,
}

impl RexServer {
    pub fn start() -> Self {
        Self::spawn(false)
    }

    /// Com o `HOME` numa pasta do teste: o `~` do Rex (e dos shells dele)
    /// é ela, nunca o home do dono.
    pub fn start_with_home() -> Self {
        Self::spawn(true)
    }

    /// O `HOME` do server de [`RexServer::start_with_home`].
    pub fn home(&self) -> PathBuf {
        self.dir.join("home")
    }

    fn spawn(own_home: bool) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        // Caminho curto: socket Unix tem limite de ~108 bytes.
        let dir = std::env::temp_dir().join(format!("exodus-app-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("init.lua"), "").unwrap();
        let sock = dir.join("rex.sock");
        let log = std::fs::File::create(dir.join("server.log")).unwrap();
        let rex = std::env::var("REX_BIN").unwrap_or_else(|_| "rex".into());
        let mut cmd = Command::new(&rex);
        if own_home {
            std::fs::create_dir_all(dir.join("home")).unwrap();
            cmd.env("HOME", dir.join("home"));
        }
        let child = cmd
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
            .unwrap_or_else(|e| panic!("não rodou `{rex}` (Rex instalado?): {e}"));
        let mut server = Self {
            child,
            dir,
            endpoint: Endpoint::Unix(sock.clone()),
        };
        server.wait_ready(&sock);
        server
    }

    fn wait_ready(&mut self, sock: &Path) {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("rex isolado saiu ({status}):\n{}", self.log());
            }
            if std::os::unix::net::UnixStream::connect(sock).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("rex isolado não subiu:\n{}", self.log());
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("server.log")).unwrap_or_default()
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
