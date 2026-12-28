//! Shutdown behaviour of the connections: nothing may leak a thread or block
//! the caller. Data tests use a scripted server (`support::fake`); the
//! control test uses an isolated Rex.

// Test-only code: failing with panic is the expected behaviour.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::support;

use std::time::{Duration, Instant};

use exodus_proto::{
    BlockId, Control, ControlEvent, DataEvent, DataStream, SessionId, StreamEnd, shell_layout,
};
use support::fake::{FakeData, send_binary, snapshot_chunk};
use support::*;

fn wait_end(s: &DataStream) -> StreamEnd {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(end) = s.end_reason() {
            return end;
        }
        assert!(Instant::now() < deadline, "reader thread did not end");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn close_during_resume_does_not_leak_the_new_connection() {
    // The second connection (the resume) answers slowly, so `close()` lands
    // while `resume()` is still waiting for its welcome.
    let server = FakeData::start(
        |n| {
            if n == 0 {
                Duration::ZERO
            } else {
                Duration::from_millis(600)
            }
        },
        |n, mut s| {
            if n == 0 {
                let _ = send_binary(&mut s, &snapshot_chunk());
            }
            // Hold the connection open and silent until the client leaves.
            let mut buf = [0u8; 64];
            while std::io::Read::read(&mut s, &mut buf).is_ok_and(|n| n > 0) {}
        },
    );
    let stream = DataStream::open(&server.endpoint, &server.ticket()).unwrap();
    assert!(matches!(next_data(&stream), DataEvent::Snapshot(_)));
    stream.interrupt();
    std::thread::sleep(Duration::from_millis(200));
    stream.close();
    assert_eq!(wait_end(&stream), StreamEnd::Closed);
}

#[test]
fn close_wakes_a_reader_blocked_on_a_full_channel() {
    let server = FakeData::start(
        |_| Duration::ZERO,
        |_, mut s| {
            let _ = send_binary(&mut s, &snapshot_chunk());
            // Endless output; stops when the client goes away.
            while send_binary(&mut s, b"output").is_ok() {}
        },
    );
    let stream = DataStream::open(&server.endpoint, &server.ticket()).unwrap();
    // Never drain: the reader fills the 256-slot channel and blocks.
    std::thread::sleep(Duration::from_millis(300));
    assert!(stream.end_reason().is_none());
    let started = Instant::now();
    stream.close();
    assert!(started.elapsed() < Duration::from_millis(500));
    assert_eq!(wait_end(&stream), StreamEnd::Closed);
}

#[test]
fn dropping_the_last_control_handle_closes_the_connection() {
    let rex = RexServer::start();
    let control = rex.control();
    let clone = control.clone();
    let events = control.events();
    drop(control);
    // A live clone keeps the connection open.
    std::thread::sleep(Duration::from_millis(200));
    assert!(!events.is_closed());
    drop(clone);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(events.recv_blocking());
    });
    let ev = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("connection stayed open after the last handle dropped");
    assert!(matches!(ev, Ok(ControlEvent::Closed(_))));
}

#[test]
fn transfer_window_moves_the_tab_to_another_session() {
    let server = RexServer::start();
    let c = server.control();
    let (from, _) = sh_session(&c);
    let (to, _) = sh_session(&c);
    let opts = serde_json::json!({ "shell": "/bin/sh", "login": false });
    let layout = exodus_proto::shell_layout(Some(opts));
    let win = block_on(c.new_window(&from, Some("vai"), layout)).unwrap();
    let first = block_on(c.view(&to)).unwrap().windows[0]
        .window_id
        .clone()
        .unwrap();
    block_on(c.transfer_window(&from, &win.window_id, &to, Some(&first))).unwrap();
    let ids = |s| -> Vec<_> {
        let view = block_on(c.view(s)).unwrap();
        view.windows
            .into_iter()
            .filter_map(|w| w.window_id)
            .collect()
    };
    assert_eq!(ids(&from).len(), 1, "saiu da sessão de origem");
    assert_eq!(
        ids(&to),
        [win.window_id.clone(), first],
        "chegou antes da primeira"
    );
    assert_eq!(
        block_on(c.view(&to)).unwrap().active_window_id,
        Some(win.window_id)
    );
    for s in [&from, &to] {
        block_on(c.destroy_session(s)).unwrap();
    }
}

/// Asks the shell for the variable and waits for `wanted`.
fn reads(c: &Control, session: &SessionId, block: &BlockId, wanted: &[u8]) {
    let stream = open_stream(c, session, block);
    block_on(c.write(session, block, "echo \"tela=$EXODUS_TELA.\"\n")).unwrap();
    read_until(&stream, wanted);
}

/// A real server hands the environment to the shell of a new session, a new
/// window, and nothing changes for a control without one.
#[test]
fn terminals_get_the_environment_of_the_control() {
    let server = RexServer::start();
    let env = vec![("EXODUS_TELA".to_owned(), "wayland-7".to_owned())];
    let c = server.control().with_terminal_env(env);
    let (session, first) = sh_session(&c);
    let opts = serde_json::json!({ "shell": "/bin/sh", "login": false });
    let win = block_on(c.new_window(&session, None, shell_layout(Some(opts)))).unwrap();
    for block in [&first, &win.block_ids[0]] {
        reads(&c, &session, block, b"tela=wayland-7.");
    }
    let bare = server.control();
    let (session, block) = sh_session(&bare);
    reads(&bare, &session, &block, b"tela=.");
}
