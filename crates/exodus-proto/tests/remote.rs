//! HTTPS transport: the same protocol code over TLS, against an isolated
//! `rex server run` behind a test TLS proxy (throwaway CA). No real host is
//! ever contacted.

// Test-only code: failing with panic is the expected behaviour, and clippy's
// `allow-*-in-tests` doesn't cover helper functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::support;

use std::path::PathBuf;
use std::time::Duration;

use exodus_proto::{ClientInfo, Control, DataEvent, Endpoint, Error};
use support::tls_proxy::{TlsProxy, Upstream};
use support::*;

fn socket(server: &RexServer) -> PathBuf {
    match &server.endpoint {
        Endpoint::Unix(path) => path.clone(),
        other => panic!("isolated server must be local: {other:?}"),
    }
}

fn connect(endpoint: &Endpoint) -> exodus_proto::Result<Control> {
    Control::connect(endpoint, &ClientInfo::default())
}

#[test]
fn control_and_data_over_tls() {
    let server = RexServer::start();
    let proxy = TlsProxy::start(Upstream::Unix(socket(&server)));
    let c = connect(&proxy.endpoint()).unwrap();
    assert_eq!(c.api_revision(), 31);
    let (session, block) = sh_session(&c);
    // Data streams go to the control's endpoint: here, through TLS too.
    let stream = open_stream(&c, &session, &block);
    assert!(matches!(next_data(&stream), DataEvent::Snapshot(s) if s.starts_with(b"GHOSTSNP")));
    block_on(c.write(&session, &block, "echo tls_$((20+3))\n")).unwrap();
    read_until(&stream, b"tls_23\r\n");
    assert!(
        proxy.accepted() >= 2,
        "control and data both went through TLS"
    );
}

#[test]
fn tls_drop_resumes_from_the_exact_byte() {
    let server = RexServer::start();
    let proxy = TlsProxy::start(Upstream::Unix(socket(&server)));
    let c = connect(&proxy.endpoint()).unwrap();
    let (session, block) = sh_session(&c);
    let stream = open_stream(&c, &session, &block);
    drain_idle(&stream, Duration::from_millis(300));
    // Bursts of ~20 KB, each cut in the middle (a network drop on the data
    // connection; the control, first, stays). Bigger bursts can leave more
    // bytes in flight (loopback TCP + proxy) than the server keeps for a
    // resume, and then it answers REJECT Unavailable.
    let mut out = Vec::new();
    for burst in 0..4u64 {
        let (from, to) = (burst * 4000 + 1, burst * 4000 + 4000);
        let cmd = format!("seq {from} {to}; echo FIN_$(({burst}+100))\n");
        block_on(c.write(&session, &block, &cmd)).unwrap();
        let marker = format!("FIN_{}\r\n", burst + 100);
        let mut cut = false;
        while !contains(&out, marker.as_bytes()) {
            match next_data(&stream) {
                DataEvent::Output(b) => out.extend_from_slice(&b),
                DataEvent::Snapshot(_) => panic!("resume must not send a new snapshot"),
                _ => {}
            }
            if !cut {
                proxy.cut(1);
                cut = true;
            }
        }
    }
    let text = String::from_utf8_lossy(&out);
    for burst in 0..4u64 {
        let (from, to) = (burst * 4000 + 1, burst * 4000 + 4000);
        let expected: String = (from..=to).map(|n| format!("{n}\r\n")).collect();
        let start = text.find(&format!("\r\n{from}\r\n")).expect("burst start") + 2;
        assert_eq!(&text[start..start + expected.len()], expected);
    }
    assert!(stream.end_reason().is_none());
    assert!(stream.resumes() >= 2, "the test must actually resume");
}

#[test]
fn control_resumes_with_token_after_tls_drop() {
    let server = RexServer::start();
    let proxy = TlsProxy::start(Upstream::Unix(socket(&server)));
    let endpoint = proxy.endpoint();
    let c = connect(&endpoint).unwrap();
    let (session, _) = sh_session(&c);
    let token = c.reconnect_token().unwrap().to_owned();
    proxy.cut(0);
    let again =
        Control::connect_with_token(&endpoint, &ClientInfo::default(), Some(&token)).unwrap();
    assert!(again.resumed());
    assert_eq!(again.client_id(), c.client_id());
    block_on(again.view(&session)).unwrap();
}

#[test]
fn untrusted_certificate_is_a_tls_error() {
    let proxy = TlsProxy::start(Upstream::Respond("HTTP/1.1 500 x\r\n\r\n"));
    // Public roots only: the test CA is unknown.
    let err = connect(&Endpoint::Https(proxy.url.clone())).unwrap_err();
    assert!(matches!(err, Error::Tls(_)), "{err:?}");
}

#[test]
fn forbidden_is_typed_with_the_server_text() {
    let body = r#"{"error": "caller is not allowed"}"#;
    let response = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let proxy = TlsProxy::start(Upstream::Respond(response.leak()));
    let err = connect(&proxy.endpoint()).unwrap_err();
    match err {
        Error::Unauthorized { status, message } => {
            assert_eq!((status, message.as_str()), (403, "caller is not allowed"));
        }
        other => panic!("expected Unauthorized, got {other:?}"),
    }
}

#[test]
fn refused_and_dns_failures_are_typed() {
    // Port 1 (tcpmux) is privileged and unused: a freed ephemeral port could
    // be taken by a proxy of a parallel test.
    let err = connect(&Endpoint::Https("https://127.0.0.1:1".into())).unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    // `.invalid` never resolves (RFC 6761); no server is contacted.
    let err = connect(&Endpoint::Https("https://exodus-test.invalid".into())).unwrap_err();
    assert!(matches!(err, Error::Dns { .. }), "{err:?}");
}
