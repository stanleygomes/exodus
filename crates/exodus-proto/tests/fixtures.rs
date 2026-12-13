//! Offline tests on recorded Rex traffic (`tests/fixtures/proto/`, captured
//! from an isolated rex 1.0.1 server, scrubbed).

// Test-only code: failing with panic is the expected behaviour, and clippy's
// `allow-*-in-tests` doesn't cover helper functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use exodus_proto::control::wire::{self, SeqTracker, ServerMsg};
use exodus_proto::data::handshake;
use exodus_proto::data::parser::StreamParser;
use exodus_proto::{BlockEvent, DataEvent, Event, SessionEvent};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../tests/fixtures/proto/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn parse_stream(chunk: usize) -> Vec<DataEvent> {
    let welcome = handshake::parse_answer(&fixture("welcome.bin")).unwrap();
    assert_eq!(welcome.grace_ms, 60_000);
    let mut parser = StreamParser::new(welcome.nonce);
    let stream = fixture("stream.bin");
    let mut events = Vec::new();
    for part in stream.chunks(chunk) {
        events.extend(parser.feed(part));
    }
    assert_eq!(parser.buffered(), 0);
    events
}

fn merge_output(events: Vec<DataEvent>) -> Vec<DataEvent> {
    let mut out: Vec<DataEvent> = Vec::new();
    for ev in events {
        match (out.last_mut(), ev) {
            (Some(DataEvent::Output(prev)), DataEvent::Output(b)) => {
                let mut joined = prev.to_vec();
                joined.extend_from_slice(&b);
                *prev = joined.into();
            }
            (_, ev) => out.push(ev),
        }
    }
    out
}

#[test]
fn recorded_terminal_stream() {
    let events = merge_output(parse_stream(usize::MAX));
    let DataEvent::Snapshot(snap) = &events[0] else {
        panic!("first event must be the snapshot");
    };
    assert!(snap.starts_with(b"GHOSTSNP"));
    assert_eq!(snap.len(), 1159);
    assert_eq!(events[1], DataEvent::Size { cols: 80, rows: 24 });
    assert_eq!(
        events[2],
        DataEvent::Output(b"echo hi\r\nhi\r\n$ ".to_vec().into())
    );
    let DataEvent::Theme(theme) = &events[3] else {
        panic!("theme expected, got {:?}", events[3]);
    };
    assert_eq!(theme.foreground.as_deref(), Some("#d6deeb"));
    assert_eq!(theme.background.as_deref(), Some("#011627"));
    assert_eq!(
        events[4],
        DataEvent::Size {
            cols: 100,
            rows: 30
        }
    );
    assert_eq!(events[5], DataEvent::Output(b"exit 3\r\n".to_vec().into()));
    assert_eq!(events[6], DataEvent::Exit { exit_code: 3 });
    assert_eq!(events.len(), 7);
}

#[test]
fn recorded_stream_is_chunking_independent() {
    let reference = merge_output(parse_stream(usize::MAX));
    for chunk in [1, 2, 7, 64, 1000] {
        assert_eq!(
            merge_output(parse_stream(chunk)),
            reference,
            "chunk {chunk}"
        );
    }
}

fn control_messages() -> Vec<ServerMsg> {
    let text = String::from_utf8(fixture("control.jsonl")).unwrap();
    let mut lines = text.lines();
    let welcome = wire::parse_welcome(lines.next().unwrap()).unwrap();
    assert_eq!(welcome.api_revision, 31);
    assert_eq!(welcome.limits.max_message_bytes, 1 << 20);
    lines.map(|l| wire::parse_server_msg(l).unwrap()).collect()
}

fn block_events() -> Vec<BlockEvent> {
    control_messages()
        .into_iter()
        .filter_map(|m| match m {
            ServerMsg::Event(e) => match e.event {
                Event::Session {
                    event: SessionEvent::Block { event, .. },
                    ..
                } => Some(event),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn recorded_responses_and_seq_gaps() {
    let mut tracker = SeqTracker::default();
    let mut gaps = Vec::new();
    let mut responses = 0;
    for msg in control_messages() {
        match msg {
            ServerMsg::Response { result, .. } => {
                assert!(result.is_ok());
                responses += 1;
            }
            ServerMsg::Event(e) => gaps.extend(tracker.observe(e.seq)),
            ServerMsg::Unknown(t) => panic!("unexpected type {t}"),
        }
    }
    assert_eq!(responses, 8);
    // The capture starts at seq 4 and the hand-picked events jump to 20.
    assert_eq!(gaps.len(), 2);
    assert_eq!((gaps[1].expected, gaps[1].got), (9, 20));
}

#[test]
fn recorded_block_events_are_typed() {
    let events = block_events();
    let BlockEvent::ProgramStatusChanged(st) = &events[1] else {
        panic!("{:?}", events[1]);
    };
    assert_eq!(
        (st.record.state.as_str(), st.record.msg.as_deref()),
        ("working", Some("hi"))
    );
    assert_eq!(st.record.owner.as_ref().map(|o| o.pid), Some(4242));
    assert!(matches!(&events[2], BlockEvent::DesktopNotification(n) if n.body == "hello"));
    assert_eq!(events[3], BlockEvent::Bell {});
    assert!(matches!(&events[4], BlockEvent::PwdChanged(p) if p.pwd.ends_with("/home/user")));
}

#[test]
fn recorded_block_events_are_typed_more() {
    let events = block_events();
    assert!(matches!(&events[5], BlockEvent::TitleChanged(_)));
    assert!(matches!(&events[6], BlockEvent::SizeChanged(s) if s.columns == 100));
    assert!(matches!(&events[7], BlockEvent::ProgramStatusRemoved(r) if r.ids == [""]));
    assert!(matches!(&events[8], BlockEvent::Unknown { name, .. } if name == "url_clicked"));
}

#[test]
fn recorded_process_and_progress_events() {
    let events = block_events();
    let BlockEvent::ProcessChanged(p) = &events[9] else {
        panic!("{:?}", events[9]);
    };
    assert_eq!(p.foreground.as_ref().map(|f| f.label()), Some("cargo"));
    assert!(matches!(&events[10], BlockEvent::ProgressReport(r) if r.progress == Some(40)));
}

#[test]
fn recorded_session_and_unknown_events() {
    let events: Vec<Event> = control_messages()
        .into_iter()
        .filter_map(|m| match m {
            ServerMsg::Event(e) => Some(e.event),
            _ => None,
        })
        .collect();
    let has = |f: &dyn Fn(&Event) -> bool| events.iter().any(f);
    assert!(has(&|e| matches!(
        e,
        Event::Session {
            event: SessionEvent::WindowClosed { .. },
            ..
        }
    )));
    assert!(has(&|e| matches!(
        e,
        Event::Session {
            event: SessionEvent::ActiveWindowChanged { window_id: None },
            ..
        }
    )));
    assert!(has(&|e| matches!(
        e,
        Event::Session {
            event: SessionEvent::SessionViewChanged { revision: 2 },
            ..
        }
    )));
    assert!(has(&|e| matches!(
        e,
        Event::Session { event: SessionEvent::BlockOwnerChanged { reason: Some(r), .. }, .. }
            if r == "take"
    )));
    assert!(has(
        &|e| matches!(e, Event::SessionCreated { session } if session.label == "fx")
    ));
    assert!(has(
        &|e| matches!(e, Event::Unknown { name, .. } if name == "hosts_changed")
    ));
    assert!(has(&|e| matches!(
        e,
        Event::Session { event: SessionEvent::Unknown { name, .. }, .. } if name == "brand_new_event"
    )));
}
