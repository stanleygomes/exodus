//! Integration tests against an isolated `rex server run` per test.

// Test-only code: failing with panic is the expected behaviour, and clippy's
// `allow-*-in-tests` doesn't cover helper functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::support;

use std::time::Duration;

use exodus_proto::{
    BlockEvent, ClientInfo, Control, DataEvent, EventScope, KeyInput, OwnMode, StreamEnd,
};
use support::*;

#[test]
fn hello_welcome_and_bootstrap() {
    let server = RexServer::start();
    let c = server.control();
    assert_eq!(c.api_revision(), 31);
    assert!(c.client_id().is_some());
    assert!(c.reconnect_token().is_some());
    assert!(!c.resumed());
    let boot = block_on(c.bootstrap(EventScope::All, None)).unwrap();
    assert!(boot.attach_all.is_empty());
    assert!(boot.selected_session.is_none());
    assert_eq!(Some(&boot.client_id), c.client_id());
}

#[test]
fn typed_keys_echo_oi_in_data_stream() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let stream = open_stream(&c, &session, &block);
    assert!(matches!(next_data(&stream), DataEvent::Snapshot(s) if s.starts_with(b"GHOSTSNP")));
    assert!(matches!(next_data(&stream), DataEvent::Size { .. }));
    drain_idle(&stream, Duration::from_millis(300));
    for ch in "echo oi".chars() {
        let key = if ch == ' ' {
            "space".to_owned()
        } else {
            format!("key_{ch}")
        };
        let handled = block_on(c.key(
            &session,
            Some(&block),
            &KeyInput::press(&key, &ch.to_string()),
        ));
        assert!(!handled.unwrap());
    }
    block_on(c.key(&session, Some(&block), &KeyInput::press("enter", "\r"))).unwrap();
    read_until(&stream, b"\r\noi\r\n");
}

#[test]
fn two_clients_see_identical_bytes() {
    let server = RexServer::start();
    let a = server.control();
    let (session, block) = sh_session(&a);
    let b = server.control();
    block_on(b.attach(&session)).unwrap();
    let sa = open_stream(&a, &session, &block);
    let sb = open_stream(&b, &session, &block);
    drain_idle(&sa, Duration::from_millis(300));
    drain_idle(&sb, Duration::from_millis(300));
    block_on(b.write(&session, &block, "seq 1 3000; echo END_$((40+2))\n")).unwrap();
    let out_a = read_until(&sa, b"END_42\r\n");
    let out_b = read_until(&sb, b"END_42\r\n");
    assert_eq!(out_a, out_b, "both clients must receive the same bytes");
    assert!(contains(&out_a, b"\r\n2999\r\n3000\r\n"));
}

#[test]
fn resume_after_drop_loses_and_repeats_nothing() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let stream = open_stream(&c, &session, &block);
    drain_idle(&stream, Duration::from_millis(300));
    block_on(c.write(&session, &block, "seq 1 20000; echo FIN_$((1+1))\n")).unwrap();
    let mut out = Vec::new();
    let mut chunks = 0;
    while !contains(&out, b"FIN_2\r\n") {
        match next_data(&stream) {
            DataEvent::Output(b) => out.extend_from_slice(&b),
            DataEvent::Snapshot(_) => panic!("resume must not send a new snapshot"),
            _ => {}
        }
        chunks += 1;
        if chunks % 3 == 1 && chunks < 20 {
            stream.interrupt();
        }
    }
    let expected: String = (1..=20000).map(|n| format!("{n}\r\n")).collect();
    let text = String::from_utf8_lossy(&out);
    let start = text.find("\r\n1\r\n2\r\n").expect("sequence start") + 2;
    assert_eq!(&text[start..start + expected.len()], expected);
    assert!(stream.end_reason().is_none());
    assert!(stream.bytes_consumed() as usize >= out.len());
    assert!(stream.resumes() >= 1, "the test must actually resume");
}

#[test]
fn own_block_and_resize_yield_size() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let stream = open_stream(&c, &session, &block);
    let owners =
        block_on(c.own_block(&session, std::slice::from_ref(&block), OwnMode::Take)).unwrap();
    assert_eq!(owners[0].owner.as_ref(), c.client_id());
    block_on(c.resize(&session, &block, 100, 30, Some((9, 18)))).unwrap();
    loop {
        if next_data(&stream)
            == (DataEvent::Size {
                cols: 100,
                rows: 30,
            })
        {
            break;
        }
    }
    let ev = wait_block_event(&c, |e| matches!(e, BlockEvent::SizeChanged(_)));
    let BlockEvent::SizeChanged(size) = ev else {
        unreachable!()
    };
    assert_eq!((size.columns, size.rows, size.cell_width_px), (100, 30, 9));
}

#[test]
fn osc_7501_reports_program_status() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    // msg and title are base64; fields are separated by ':'.
    let cmd = "printf '\\033]7501;state=working:app=cargo:msg=aGk=\\007'\n";
    block_on(c.write(&session, &block, cmd)).unwrap();
    let ev = wait_block_event(&c, |e| matches!(e, BlockEvent::ProgramStatusChanged(_)));
    let BlockEvent::ProgramStatusChanged(st) = ev else {
        unreachable!()
    };
    assert_eq!(st.record.state, "working");
    assert_eq!(st.record.app.as_deref(), Some("cargo"));
    assert_eq!(st.record.msg.as_deref(), Some("hi"));
    let records = block_on(c.program_status(&session, &block)).unwrap();
    assert_eq!(records[0].state, "working");
}

#[test]
fn osc_9_and_bell_reach_control() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    block_on(c.write(
        &session,
        &block,
        "printf '\\033]9;hello\\007'; printf '\\007'\n",
    ))
    .unwrap();
    let ev = wait_block_event(&c, |e| matches!(e, BlockEvent::DesktopNotification(_)));
    let BlockEvent::DesktopNotification(n) = ev else {
        unreachable!()
    };
    assert_eq!((n.title.as_str(), n.body.as_str()), ("", "hello"));
    wait_block_event(&c, |e| matches!(e, BlockEvent::Bell {}));
}

#[test]
fn child_exit_and_paste_and_queries() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let stream = open_stream(&c, &session, &block);
    drain_idle(&stream, Duration::from_millis(300));
    let process = block_on(c.process(&session, &block)).unwrap();
    assert!(process.child.is_some_and(|p| p.pid > 0));
    let dir = block_on(c.list_dir(&session, &block, "/", false)).unwrap();
    assert_eq!(dir.status, "ok");
    block_on(c.paste(&session, &block, "exit 7\r")).unwrap();
    loop {
        if let DataEvent::Exit { exit_code } = next_data(&stream) {
            assert_eq!(exit_code, 7);
            break;
        }
    }
    let ev = wait_block_event(&c, |e| matches!(e, BlockEvent::ChildExited(_)));
    assert!(matches!(ev, BlockEvent::ChildExited(x) if x.exit_code == 7));
}

#[test]
fn window_lifecycle_and_closed_stream() {
    let server = RexServer::start();
    let c = server.control();
    let (session, _) = sh_session(&c);
    let opts = serde_json::json!({ "shell": "/bin/sh", "login": false });
    let win = block_on(c.new_window(
        &session,
        Some("two"),
        exodus_proto::shell_layout(Some(opts)),
    ))
    .unwrap();
    let view = block_on(c.view(&session)).unwrap();
    assert_eq!(view.windows.len(), 2);
    assert_eq!(view.active_window_id.as_ref(), Some(&win.window_id));
    let first = view.windows[0].window_id.clone().unwrap();
    block_on(c.move_window(&session, &win.window_id, Some(&first))).unwrap();
    block_on(c.focus_window(&session, &first)).unwrap();
    let stream = open_stream(&c, &session, &win.block_ids[0]);
    block_on(c.close_window(&session, &win.window_id)).unwrap();
    while !stream.events().is_closed() || !stream.events().is_empty() {
        let _ = stream.events().try_recv();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(stream.end_reason(), Some(StreamEnd::BlockClosed));
    block_on(c.destroy_session(&session)).unwrap();
}

#[test]
fn control_reconnect_token_resumes_client() {
    let server = RexServer::start();
    let c = server.control();
    let (session, _) = sh_session(&c);
    let token = c.reconnect_token().unwrap().to_owned();
    let id = c.client_id().cloned();
    c.interrupt();
    let again = Control::connect_with_token(&server.endpoint, &ClientInfo::default(), Some(&token))
        .unwrap();
    assert!(again.resumed());
    assert_eq!(again.client_id().cloned(), id);
    // Still attached: session calls work without attaching again.
    block_on(again.view(&session)).unwrap();
    let err = block_on(c.list_sessions()).unwrap_err();
    assert!(matches!(err, exodus_proto::Error::Disconnected));
}
