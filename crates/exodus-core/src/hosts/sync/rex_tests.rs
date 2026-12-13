//! End to end against a disposable `rex server run` (own socket, state dir
//! and empty config; killed on drop). Never touches the owner's server.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use exodus_proto::{ClientInfo, Control, ControlEvent, Endpoint, Event};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::*;

const TIMEOUT: Duration = Duration::from_secs(15);

struct RexServer {
    child: Child,
    dir: PathBuf,
    sock: PathBuf,
}

impl RexServer {
    fn start() -> Self {
        // Short path: Unix socket paths are limited to ~108 bytes.
        let dir = std::env::temp_dir().join(format!("exodus-hosts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("init.lua"), "").unwrap();
        let sock = dir.join("rex.sock");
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
            .stderr(Stdio::null())
            .spawn()
            .unwrap_or_else(|e| panic!("could not run `{rex}` (is Rex installed?): {e}"));
        let server = Self { child, dir, sock };
        let deadline = Instant::now() + TIMEOUT;
        while std::os::unix::net::UnixStream::connect(&server.sock).is_err() {
            assert!(
                Instant::now() < deadline,
                "isolated rex server did not come up"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        server
    }

    fn control(&self) -> Control {
        let client = ClientInfo {
            name: "exodus-core-test".into(),
            ..ClientInfo::default()
        };
        Control::connect(&Endpoint::Unix(self.sock.clone()), &client).unwrap()
    }
}

impl Drop for RexServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn call<T: DeserializeOwned>(c: &Control, method: &str, payload: Value) -> T {
    pollster::block_on(c.call(method, payload)).unwrap()
}

fn send<T: DeserializeOwned>(c: &Control, op: &HostOp) -> T {
    call(c, op.method(), op.payload().unwrap())
}

fn list(c: &Control) -> HostList {
    call(c, "hosts.list", serde_json::json!({}))
}

/// Waits for `hosts_changed` and returns its payload.
fn hosts_changed(c: &Control) -> Value {
    let rx = c.events();
    let deadline = Instant::now() + TIMEOUT;
    while Instant::now() < deadline {
        match rx.try_recv() {
            Ok(ControlEvent::Event(msg)) => {
                if let Event::Unknown { name, raw } = msg.event
                    && name == "hosts_changed"
                {
                    return raw;
                }
            }
            Ok(ControlEvent::Closed(r)) => panic!("control closed: {r:?}"),
            Ok(_) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("hosts_changed not seen in time");
}

#[test]
fn put_list_remove_and_hosts_changed_against_isolated_rex() {
    let server = RexServer::start();
    let (app, other) = (server.control(), server.control());
    let mut sync = HostSync::default();
    assert!(sync.apply_list(list(&app)).is_empty());

    // Another client adds a host with an unknown field.
    let new = serde_json::from_value(serde_json::json!({
        "id": "host:0199abcd-1234-7abc-8def-0123456789ab",
        "label": "studio",
        "endpoints": ["studio.example.ts.net", "192.168.1.20:7297"],
        "future": {"k": [1, 2]}
    }))
    .unwrap();
    let put: PutResult = send(&other, &HostSync::default().put(new).unwrap());
    let event = hosts_changed(&app);
    assert_eq!(event["hash"], put.hash.as_str());
    assert!(sync.on_hosts_changed(&event).unwrap());
    let d = sync.apply_list(list(&app));
    assert_eq!(d.added.len(), 1);
    assert_eq!(sync.hash(), Some(put.hash.as_str()));
    assert!(!sync.on_hosts_changed(&event).unwrap());

    // Rename keeps the unknown field on the server.
    let id = sync.hosts()[0].id.clone();
    let renamed: PutResult = send(&app, &sync.rename(&id, "lab").unwrap());
    assert_eq!(
        renamed.host.extra["future"],
        serde_json::json!({"k": [1, 2]})
    );
    sync.apply_put(renamed);
    assert!(sync.on_hosts_changed(&hosts_changed(&app)).unwrap());
    sync.apply_list(list(&app));
    assert_eq!(sync.hosts()[0].label, "lab");

    let removed: RemoveResult = send(&app, &sync.remove(&id).unwrap());
    assert!(removed.removed);
    sync.apply_remove(&id, &removed);
    assert!(sync.on_hosts_changed(&hosts_changed(&app)).unwrap());
    let d = sync.apply_list(list(&app));
    assert!(d.is_empty() && sync.hosts().is_empty());
}
