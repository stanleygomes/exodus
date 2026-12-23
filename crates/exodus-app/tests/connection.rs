//! Cola proto ↔ term contra um rex server isolado (nunca o do dono):
//! snapshot + saída chegam ao `Term`, `echo oi` volta na tela, o resize
//! (como dono) chega ao terminal e a retomada do stream não perde nada.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use crate::support;

use std::time::{Duration, Instant};

use exodus_app::connection::{self, Applied, Pick, Target, apply};
use exodus_app::terminal_view::keys::to_key_input;
use exodus_proto::{Control, DataStream, OwnMode};
use exodus_term::Term;
use gpui::{Keystroke, Modifiers};
use support::{RexServer, TIMEOUT, block_on};

fn setup(server: &RexServer) -> (Control, Target) {
    let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    let pick = Pick {
        session: None,
        shell_options: Some(serde_json::json!({ "shell": "/bin/sh", "login": false })),
    };
    let target = block_on(connection::open(&control, &pick)).unwrap();
    assert_eq!(target.label, connection::NEW_SESSION_LABEL);
    (control, target)
}

/// Aplica eventos até `done(term, applied)` ou estoura o tempo.
fn pump(stream: &DataStream, term: &mut Term, mut done: impl FnMut(&Term, Applied) -> bool) {
    let rx = stream.events();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        assert!(
            Instant::now() < deadline,
            "tempo esgotado; tela:\n{}",
            term.screen_text().unwrap()
        );
        match rx.try_recv() {
            Ok(ev) => {
                let applied = apply(term, ev).unwrap();
                if done(term, applied) {
                    return;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn type_text(control: &Control, target: &Target, text: &str) {
    for ch in text.chars() {
        let (key, key_char) = match ch {
            ' ' => ("space".to_owned(), Some(" ".to_owned())),
            '\r' => ("enter".to_owned(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        let ks = Keystroke {
            modifiers: Modifiers::none(),
            key,
            key_char,
        };
        let handled = block_on(control.key(
            &target.session,
            Some(&target.block),
            &to_key_input(&ks, false),
        ));
        assert!(!handled.unwrap());
    }
}

fn has_line(term: &Term, line: &str) -> bool {
    count_lines(term, line) > 0
}

fn count_lines(term: &Term, line: &str) -> usize {
    term.screen_text()
        .unwrap()
        .lines()
        .filter(|l| l.trim_end() == line)
        .count()
}

#[test]
fn snapshot_echo_resize_e_retomada() {
    let server = RexServer::start();
    let (control, target) = setup(&server);
    let stream = block_on(connection::open_stream(&control, &target)).unwrap();
    let mut term = Term::new(80, 24, 1_000_000).unwrap();
    let mut seen_snapshot = false;
    pump(&stream, &mut term, |_, a| {
        seen_snapshot |= a == Applied::Snapshot;
        matches!(a, Applied::Size { .. })
    });
    assert!(seen_snapshot, "o stream começa pelo snapshot");

    type_text(&control, &target, "echo oi\r");
    pump(&stream, &mut term, |t, _| has_line(t, "oi"));

    block_on(control.own_block(
        &target.session,
        std::slice::from_ref(&target.block),
        OwnMode::Take,
    ))
    .unwrap();
    block_on(control.resize(&target.session, &target.block, 100, 30, Some((9, 18)))).unwrap();
    pump(&stream, &mut term, |_, a| {
        a == (Applied::Size {
            cols: 100,
            rows: 30,
        })
    });
    assert_eq!(term.size().unwrap(), (100, 30));

    stream.interrupt();
    type_text(&control, &target, "echo volta_$((40+2))\r");
    pump(&stream, &mut term, |t, _| has_line(t, "volta_42"));
    // Um marcador depois: o que viesse duplicado da retomada já chegou.
    type_text(&control, &target, "echo fim_$((1+1))\r");
    pump(&stream, &mut term, |t, _| has_line(t, "fim_2"));
    assert_eq!(count_lines(&term, "volta_42"), 1, "retomada duplicou bytes");
    assert!(stream.resumes() >= 1, "o stream retomou depois da queda");
    assert!(has_line(&term, "oi"), "nada da tela antiga se perdeu");
}

#[test]
fn mouse_vai_para_o_programa_que_pediu() {
    use exodus_app::terminal_view::input_payloads::{mouse_payload, wheel_payload};
    use exodus_term::GridPos;
    use gpui::MouseButton;

    let server = RexServer::start();
    let (control, target) = setup(&server);
    let stream = block_on(connection::open_stream(&control, &target)).unwrap();
    let mut term = Term::new(80, 24, 1_000_000).unwrap();
    pump(&stream, &mut term, |_, a| matches!(a, Applied::Size { .. }));
    block_on(control.own_block(
        &target.session,
        std::slice::from_ref(&target.block),
        OwnMode::Take,
    ))
    .unwrap();
    let cmd = "printf '\\033[?1002h\\033[?1006h'; cat -v\n";
    block_on(control.write(&target.session, &target.block, cmd)).unwrap();
    pump(&stream, &mut term, |t, _| t.mouse_tracking().unwrap());
    let at = GridPos::new(5, 3);
    for (action, button) in [
        ("press", MouseButton::Left),
        ("release", MouseButton::Left),
        ("press", MouseButton::Right),
    ] {
        let ev = serde_json::json!({ "type": "mouse", "payload": mouse_payload(action, button, at, &Modifiers::none()) });
        block_on(control.block_event(&target.session, &target.block, ev)).unwrap();
    }
    let ev = serde_json::json!({ "type": "wheel", "payload": wheel_payload(-1.0, at, &Modifiers::none()) });
    block_on(control.block_event(&target.session, &target.block, ev)).unwrap();
    block_on(control.write(&target.session, &target.block, "\n")).unwrap();
    pump(&stream, &mut term, |t, _| {
        t.screen_text().unwrap().contains("^[[<64;6;4M")
    });
    let screen = term.screen_text().unwrap();
    // SGR: esquerdo aperta/solta, direito aperta, roda para cima.
    assert!(
        screen.contains("^[[<0;6;4M^[[<0;6;4m^[[<2;6;4M^[[<64;6;4M"),
        "{screen}"
    );
}
