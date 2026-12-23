//! Busca no terminal com saída real de um rex server isolado (nunca o do
//! dono): texto conhecido no histórico, linha quebrada e caractere largo;
//! a barra (`FindState`) conta, anda entre as ocorrências e o `Term` rola
//! até cada uma.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use crate::support;

use std::time::{Duration, Instant};

use exodus_app::connection::{self, Applied, Pick, Target, apply};
use exodus_app::terminal_view::find::state::FindState;
use exodus_app::terminal_view::keys::to_key_input;
use exodus_proto::{Control, DataStream, OwnMode};
use exodus_term::{SearchProgress, Term};
use gpui::{Keystroke, Modifiers};
use support::{RexServer, TIMEOUT, block_on};

fn pump(stream: &DataStream, term: &mut Term, mut done: impl FnMut(&Term, Applied) -> bool) {
    let rx = stream.events();
    let deadline = Instant::now() + TIMEOUT;
    loop {
        assert!(Instant::now() < deadline, "tempo esgotado");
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
        block_on(control.key(
            &target.session,
            Some(&target.block),
            &to_key_input(&ks, false),
        ))
        .unwrap();
    }
}

/// O comando nunca contém a palavra inteira (o eco dele não conta).
const SCRIPT: &str = "n=agu; n=\"${n}lha\"; i=0; while [ $i -lt 300 ]; do \
    echo \"linha $i\"; [ $((i%60)) = 7 ] && echo \"xx $n\"; i=$((i+1)); done; \
    printf '%036d%s\\n' 0 $n; printf '\\346\\227\\245%s\\n' $n; echo fim_$((2+3))\r";

/// Terminal de 40x10 com o resultado do `SCRIPT` (quase tudo no histórico).
fn terminal_with_output(server: &RexServer) -> Term {
    let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    let pick = Pick {
        session: None,
        shell_options: Some(serde_json::json!({ "shell": "/bin/sh", "login": false })),
    };
    let target = block_on(connection::open(&control, &pick)).unwrap();
    block_on(control.own_block(
        &target.session,
        std::slice::from_ref(&target.block),
        OwnMode::Take,
    ))
    .unwrap();
    let stream = block_on(connection::open_stream(&control, &target)).unwrap();
    let mut term = Term::new(80, 24, 1_000_000).unwrap();
    pump(&stream, &mut term, |_, a| matches!(a, Applied::Size { .. }));
    block_on(control.resize(&target.session, &target.block, 40, 10, Some((9, 18)))).unwrap();
    pump(&stream, &mut term, |_, a| {
        a == Applied::Size { cols: 40, rows: 10 }
    });
    type_text(&control, &target, SCRIPT);
    pump(&stream, &mut term, |t, _| {
        t.screen_text()
            .unwrap()
            .lines()
            .any(|l| l.trim_end() == "fim_5")
    });
    term
}

#[test]
fn acha_todas_e_rola_ate_cada_uma() {
    let server = RexServer::start();
    let mut term = terminal_with_output(&server);
    let mut find = FindState::default();
    find.open();
    find.set_query("agulha");
    term.search_set(find.query(), find.options()).unwrap();
    while term.search_step(4).unwrap() == SearchProgress::Running {}
    let first = find.apply_matches(term.search_matches().unwrap());

    // 5 no laço + 1 quebrada + 1 depois do caractere largo.
    assert_eq!(
        find.counter(),
        exodus_app::t!("find.counter", current = 1, total = 7)
    );
    let mut seen = vec![first.unwrap()];
    for _ in 1..7 {
        seen.push(find.older().unwrap());
    }
    // Deu a volta: a próxima é a primeira de novo.
    assert_eq!(find.older(), first);
    seen.sort_by_key(|m| m.start);
    let wrapped = seen.iter().filter(|m| m.end.row == m.start.row + 1).count();
    assert_eq!(wrapped, 1, "uma ocorrência atravessa a quebra de linha");
    let wide = seen.last().unwrap();
    assert_eq!(
        (wide.start.col, wide.end.col),
        (2, 7),
        "depois de 日 (2 células)"
    );

    for m in &seen {
        term.scroll_to_row(m.start.row).unwrap();
        let bar = term.scrollbar().unwrap();
        let y = usize::try_from(m.start.row - bar.offset).unwrap();
        let text = term.frame().unwrap().rows()[y].text();
        assert!(text.contains("agul"), "linha {y} da viewport: {text:?}");
        let spans = find.spans(bar.offset, 10, 40);
        assert!(
            spans
                .iter()
                .any(|s| usize::from(s.row) == y && s.col == m.start.col)
        );
    }
}
