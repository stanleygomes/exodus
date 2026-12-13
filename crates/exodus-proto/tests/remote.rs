//! HTTPS transport: the same protocol code over TLS, against an isolated
//! `rex server run` behind a test TLS proxy (throwaway CA). No real host is
//! ever contacted.

// Test-only code: failing with panic is the expected behaviour, and clippy's
// `allow-*-in-tests` doesn't cover helper functions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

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
            // Network drop on the data connections; control (first) stays.
            proxy.cut(1);
        }
    }
    let expected: String = (1..=20000).map(|n| format!("{n}\r\n")).collect();
    let text = String::from_utf8_lossy(&out);
    let start = text.find("\r\n1\r\n2\r\n").expect("sequence start") + 2;
    assert_eq!(&text[start..start + expected.len()], expected);
    assert!(stream.end_reason().is_none());
    assert!(stream.resumes() >= 1, "the test must actually resume");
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
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let err = connect(&Endpoint::Https(format!("https://127.0.0.1:{port}"))).unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    // `.invalid` never resolves (RFC 6761); no server is contacted.
    let err = connect(&Endpoint::Https("https://exodus-test.invalid".into())).unwrap_err();
    assert!(matches!(err, Error::Dns { .. }), "{err:?}");
}
