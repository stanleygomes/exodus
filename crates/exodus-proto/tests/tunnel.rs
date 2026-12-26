//! Ports of a terminal (`terminal.ports`, `ports_changed`) and dial
//! tunnels (`session.new_block` + `rex.data.bytes.v1` per connection)
//! against an isolated server.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::support;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::time::Duration;

use exodus_proto::{BlockEvent, Forward};
use support::*;

/// A free port on 127.0.0.1 (taken and released).
fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[test]
fn a_port_opened_in_the_terminal_is_reported() {
    let server = RexServer::start();
    let c = server.control();
    let (session, block) = sh_session(&c);
    let port = free_port();
    let cmd = format!("exec python3 -m http.server {port} --bind 127.0.0.1\n");
    block_on(c.write(&session, &block, &cmd)).unwrap();
    let seen = wait_block_event(
        &c,
        |e| matches!(e, BlockEvent::PortsChanged(p) if p.tcp_ports().contains(&port)),
    );
    let BlockEvent::PortsChanged(p) = seen else {
        unreachable!()
    };
    assert!(p.holder(port).is_some_and(|h| h.contains("python")));
    let now = block_on(c.terminal_ports(&session, &block)).unwrap();
    assert_eq!(now.tcp_ports(), vec![port]);
}

/// Echoes every connection until the client half-closes.
fn echo_server() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                s.read_to_end(&mut buf).unwrap();
                s.write_all(&buf).unwrap();
            });
        }
    });
    port
}

#[test]
fn a_dial_tunnel_relays_both_ways_and_closes() {
    let server = RexServer::start();
    let c = server.control();
    let (session, _) = sh_session(&c);
    let target = echo_server();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = listener.local_addr().unwrap().to_string();
    let block = block_on(c.new_dial_tunnel(&session, "127.0.0.1", target, &local)).unwrap();
    let fwd = Forward::start(listener, c.clone(), session.clone(), block.clone()).unwrap();
    // Bigger than one data message, and twice at once.
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    let round = |data: Vec<u8>| {
        let addr = fwd.local_addr();
        std::thread::spawn(move || {
            let mut s = TcpStream::connect(addr).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            s.write_all(&data).unwrap();
            s.shutdown(Shutdown::Write).unwrap();
            let mut back = Vec::new();
            s.read_to_end(&mut back).unwrap();
            back
        })
    };
    let (a, b) = (round(big.clone()), round(b"oi".to_vec()));
    assert_eq!(a.join().unwrap(), big);
    assert_eq!(b.join().unwrap(), b"oi");

    let blocks = block_on(c.list_blocks(&session)).unwrap();
    assert!(
        blocks
            .iter()
            .any(|b| b.block_id == block && b.is_dial_tunnel())
    );
    let info = block_on(c.tunnel_info(&session, &block)).unwrap();
    assert_eq!(info.target_port(), Some(target));
    assert_eq!(info.local_port(), Some(fwd.local_addr().port()));

    block_on(c.close_block(&session, &block)).unwrap();
    let blocks = block_on(c.list_blocks(&session)).unwrap();
    assert!(!blocks.iter().any(|b| b.block_id == block));
    drop(fwd);
}

#[test]
fn closing_a_forward_removes_its_block() {
    let server = RexServer::start();
    let c = server.control();
    let (session, _) = sh_session(&c);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let local = listener.local_addr().unwrap().to_string();
    let block = block_on(c.new_dial_tunnel(&session, "127.0.0.1", 1, &local)).unwrap();
    let fwd = Forward::start(listener, c.clone(), session.clone(), block.clone()).unwrap();
    let addr = fwd.local_addr();
    fwd.close(Duration::from_secs(5)).unwrap();
    let blocks = block_on(c.list_blocks(&session)).unwrap();
    assert!(!blocks.iter().any(|b| b.block_id == block));
    assert!(TcpStream::connect(addr).is_err(), "still listening");
}
