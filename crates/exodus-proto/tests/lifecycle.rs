//! Shutdown behaviour of the connections: nothing may leak a thread or block
//! the caller. Data tests use a scripted server (`support::fake`); the
//! control test uses an isolated Rex.

// Test-only code: failing with panic is the expected behaviour.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use exodus_proto::{ControlEvent, DataEvent, DataStream, StreamEnd};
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
