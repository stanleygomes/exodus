//! Casos de borda contra um rex server isolado (nunca o do dono): colagem
//! grande em pedaços, bracketed paste com marcador dentro do texto, sessão
//! que sumiu (sem reconectar para sempre) e reconexão do control.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use crate::support;

use std::time::{Duration, Instant};

use exodus_app::connection::{self, Applied, Pick, Target, apply, is_gone};
use exodus_app::terminal_view::paste::{CHUNK_JSON_BYTES, chunks};
use exodus_proto::{Control, DataStream, OwnMode, shell_layout};
use exodus_term::Term;
use support::{RexServer, TIMEOUT, block_on};

fn sh() -> Pick {
    Pick {
        session: None,
        shell_options: Some(serde_json::json!({ "shell": "/bin/sh", "login": false })),
    }
}

/// Control + terminal + stream já no tamanho inicial, como dono.
fn ready(server: &RexServer) -> (Control, Target, DataStream, Term) {
    let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    let target = block_on(connection::open(&control, &sh())).unwrap();
    block_on(control.own_block(
        &target.session,
        std::slice::from_ref(&target.block),
        OwnMode::Take,
    ))
    .unwrap();
    let stream = block_on(connection::open_stream(&control, &target)).unwrap();
    let mut term = Term::new(200, 50, 1_000_000).unwrap();
    pump(&stream, &mut term, |_| false, true);
    (control, target, stream, term)
}

/// Aplica eventos até `done(term)` (ou até o primeiro `Size`).
fn pump(stream: &DataStream, term: &mut Term, mut done: impl FnMut(&Term) -> bool, size: bool) {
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
                if (size && matches!(applied, Applied::Size { .. })) || done(term) {
                    return;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn paste(control: &Control, target: &Target, text: &str) -> exodus_proto::Result<()> {
    block_on(control.paste(&target.session, &target.block, text))
}

#[test]
fn colagem_grande_chega_inteira_e_na_ordem() {
    let server = RexServer::start();
    let (control, target, stream, mut term) = ready(&server);
    let out = std::env::temp_dir().join(format!("exodus-paste-{}", std::process::id()));
    let text: String = (0..120_000).map(|i| format!("ação {i}\n")).collect();
    // `PRONTO` só sai depois do `stty raw -echo`: colar antes disso cai na
    // linha em modo canônico, com eco (foi o que falhou no CI lento).
    let cmd = format!(
        "stty raw -echo; printf 'PRONTO\\r\\n'; head -c {} > '{}'; stty sane; echo FIM\n",
        text.len(),
        out.display()
    );
    block_on(control.write(&target.session, &target.block, &cmd)).unwrap();
    pump(&stream, &mut term, |t| has_line(t, "PRONTO"), false);
    // Uma colagem só passa do limite de mensagem do control.
    assert!(paste(&control, &target, &text).is_err());
    let parts = chunks(&text, CHUNK_JSON_BYTES);
    assert!(parts.len() > 2, "{} pedaços", parts.len());
    for part in parts {
        paste(&control, &target, part).unwrap();
    }
    pump(
        &stream,
        &mut term,
        |t| t.screen_text().unwrap().contains("\nFIM"),
        false,
    );
    let got = std::fs::read_to_string(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    // Como os terminais, o server troca LF por CR na colagem.
    let got = got.replace('\r', "\n");
    assert!(
        got == text,
        "colagem chegou diferente ({} bytes)",
        got.len()
    );
}

#[test]
fn marcador_de_fim_dentro_da_colagem() {
    let server = RexServer::start();
    let (control, target, stream, mut term) = ready(&server);
    let cmd = "printf '\\033[?2004h'; echo PRONTO; cat -v\n";
    block_on(control.write(&target.session, &target.block, cmd)).unwrap();
    pump(&stream, &mut term, |t| has_line(t, "PRONTO"), false);
    paste(&control, &target, "a\x1b[201~b").unwrap();
    block_on(control.write(&target.session, &target.block, "\n")).unwrap();
    // O Rex (1.0) troca o ESC de dentro do texto por espaço: o marcador
    // colado não fecha a colagem, então o client manda o texto como está.
    pump(
        &stream,
        &mut term,
        |t| has_line(t, "^[[200~a [201~b^[[201~"),
        false,
    );
}

fn has_line(term: &Term, line: &str) -> bool {
    term.screen_text()
        .unwrap()
        .lines()
        .any(|l| l.trim_end() == line)
}

#[test]
fn sessao_que_sumiu_nao_e_reconectavel() {
    let server = RexServer::start();
    let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    // Uma sessão fica viva (o server isolado sai sem nenhuma).
    let _keep = block_on(connection::open(&control, &sh())).unwrap();
    let layout = shell_layout(sh().shell_options);
    let created = block_on(control.create_session("efemera", vec![layout])).unwrap();
    let pick = Pick {
        session: Some(created.session_id.to_string()),
        shell_options: None,
    };
    let target = block_on(connection::open(&control, &pick)).unwrap();
    block_on(control.destroy_session(&target.session)).unwrap();

    let e = block_on(connection::open(&control, &pick)).unwrap_err();
    assert!(is_gone(&e), "reabrir a sessão: {e:#}");
    let e = block_on(connection::open_stream(&control, &target)).unwrap_err();
    assert!(is_gone(&e), "data.connect: {e:#}");
    let offline = anyhow::Error::new(exodus_proto::Error::Disconnected);
    assert!(!is_gone(&offline), "queda de rede é reconectável");
}

#[test]
fn control_volta_com_o_token_e_acha_o_mesmo_terminal() {
    let server = RexServer::start();
    let (control, target, stream, _term) = ready(&server);
    drop(stream);
    let token = control.reconnect_token().map(str::to_owned);
    assert!(token.is_some());
    control.interrupt();
    let again = block_on(connection::connect(server.endpoint.clone(), token)).unwrap();
    assert!(again.resumed(), "o server reconheceu o client");
    let pick = Pick {
        session: Some(target.session.to_string()),
        shell_options: None,
    };
    let back = block_on(connection::open(&again, &pick)).unwrap();
    assert_eq!(back, target);
    let stream = open_retrying(&again, &back);
    let mut term = Term::new(200, 50, 1_000_000).unwrap();
    block_on(again.write(&back.session, &back.block, "echo de_$((1+1))_volta\n")).unwrap();
    pump(&stream, &mut term, |t| has_line(t, "de_2_volta"), false);
}

/// O stream velho fecha numa thread: até lá o server diz `AlreadyConnected`
/// (o app trata como falha passageira, com recuo).
fn open_retrying(control: &Control, target: &Target) -> DataStream {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match block_on(connection::open_stream(control, target)) {
            Ok(stream) => return stream,
            Err(e) if Instant::now() < deadline && !is_gone(&e) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => panic!("stream não reabriu: {e:#}"),
        }
    }
}
