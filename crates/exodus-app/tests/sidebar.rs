//! Estado da lateral contra um rex server isolado (nunca o do dono): o
//! modelo (`workspace`) com o mesmo código de rede do app (`net`), sem
//! janela. Criar, fechar, reabrir e mover aparecem; mudança feita por
//! outro client aparece; o ícone sai da `detect` pela pasta do processo.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

mod support;

use std::time::{Duration, Instant};

use exodus_app::connection;
use exodus_app::workspace::net::{self, close_window, undo_close};
use exodus_app::workspace::order::plan_tab_drop;
use exodus_app::workspace::{Effect, Session, Workspace};
use exodus_core::sort::SortMode;
use exodus_proto::{Control, ControlEvent, EventScope, SessionId, shell_layout};
use serde_json::json;
use support::{RexServer, TIMEOUT, block_on};

const H: &str = "local";

/// A lateral: um control assinando tudo e o modelo.
struct Side {
    control: Control,
    ws: Workspace,
}

impl Side {
    fn new(server: &RexServer) -> Self {
        let control = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
        let mut side = Self {
            control,
            ws: Workspace::new(),
        };
        side.ws.add_host(H, "local");
        side.resync();
        side
    }

    fn resync(&mut self) {
        let list = block_on(self.control.attach_all(EventScope::All)).unwrap();
        let fx = self.ws.set_sessions(H, &list);
        self.run(fx);
    }

    fn run(&mut self, mut queue: Vec<Effect>) {
        while let Some(effect) = queue.pop() {
            let outcome = block_on(net::request(&self.control, effect));
            queue.extend(self.ws.apply_outcome(outcome));
        }
    }

    /// Aplica eventos até `cond` valer (ou estoura o tempo).
    fn until(&mut self, what: &str, cond: impl Fn(&Workspace) -> bool) {
        let rx = self.control.events();
        let deadline = Instant::now() + TIMEOUT;
        while !cond(&self.ws) {
            assert!(
                Instant::now() < deadline,
                "tempo esgotado: {what}\n{:#?}",
                self.ws.hosts
            );
            match rx.try_recv() {
                Ok(ControlEvent::Event(msg)) => {
                    let fx = self.ws.apply_event(H, &msg.event);
                    self.run(fx);
                }
                Ok(ControlEvent::Gap(_) | ControlEvent::Overflow { .. }) => self.resync(),
                Ok(ControlEvent::Closed(why)) => panic!("control caiu: {why:?}"),
                Err(_) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    fn session(&self, id: &SessionId) -> Option<&Session> {
        self.ws.session(H, id)
    }
}

fn sh() -> serde_json::Value {
    shell_layout(Some(json!({ "shell": "/bin/sh", "login": false })))
}

fn labels(s: &Session) -> Vec<String> {
    s.tabs.iter().map(|t| t.window.to_string()).collect()
}

#[test]
fn outro_client_cria_fecha_e_move_e_a_lateral_acompanha() {
    let server = RexServer::start();
    let other = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    let created = block_on(other.create_session("dev", vec![sh()])).unwrap();
    let id = created.session_id.clone();
    block_on(other.attach(&id)).unwrap();
    let mut side = Side::new(&server);
    side.until("sessão com uma aba", |ws| {
        ws.session(H, &id)
            .is_some_and(|s| s.tabs.len() == 1 && s.tabs[0].block.is_some())
    });
    let second = block_on(other.new_window(&id, None, sh())).unwrap();
    let third = block_on(other.new_window(&id, None, sh())).unwrap();
    side.until("três abas", |ws| {
        ws.session(H, &id).is_some_and(|s| s.tabs.len() == 3)
    });
    let first = side.session(&id).unwrap().tabs[0].window.clone();
    block_on(other.move_window(&id, &first, None)).unwrap();
    let want = vec![
        second.window_id.to_string(),
        third.window_id.to_string(),
        first.to_string(),
    ];
    side.until("ordem nova", |ws| {
        ws.session(H, &id).is_some_and(|s| labels(s) == want)
    });
    let closed = block_on(other.close_window(&id, &second.window_id));
    closed.unwrap_or_else(|e| panic!("close_window: {e}"));
    side.until("aba fechada some", |ws| {
        ws.session(H, &id).is_some_and(|s| s.tabs.len() == 2)
    });
    let created = block_on(other.create_session("ops", vec![sh()])).unwrap();
    side.until("sessão nova", |ws| {
        ws.host(H).is_some_and(|h| h.sessions.len() == 2)
    });
    // Destruir (como fechar) exige estar anexado à sessão.
    block_on(other.attach(&created.session_id)).unwrap();
    block_on(other.destroy_session(&created.session_id)).unwrap();
    side.until("sessão destruída", |ws| {
        ws.host(H).is_some_and(|h| h.sessions.len() == 1)
    });
}

#[test]
fn criar_fechar_reabrir_e_arrastar_pela_lateral() {
    let server = RexServer::start();
    let mut side = Side::new(&server);
    let control = side.control.clone();
    let created = block_on(control.create_session("dev", vec![sh()])).unwrap();
    let id = created.session_id.clone();
    let new = block_on(control.new_window(&id, None, sh())).unwrap();
    side.until("duas abas", |ws| {
        ws.session(H, &id).is_some_and(|s| s.tabs.len() == 2)
    });
    block_on(close_window(&control, &id, &new.window_id)).unwrap();
    side.until("fechada", |ws| {
        ws.session(H, &id).is_some_and(|s| s.tabs.len() == 1)
    });
    let back = block_on(undo_close(&control)).unwrap();
    assert_eq!(back.as_ref().map(|(s, _)| s), Some(&id));
    side.until("reaberta", |ws| {
        ws.session(H, &id).is_some_and(|s| s.tabs.len() == 2)
    });
    // Arrastar a segunda aba para o topo: um move_window e a ordem nova
    // volta pelo evento.
    let session = side.session(&id).unwrap().clone();
    let drop = plan_tab_drop(&session, SortMode::Manual, 1, 0).unwrap();
    for (window, before) in &drop.moves {
        block_on(control.move_window(&id, window, before.as_ref())).unwrap();
    }
    let want: Vec<String> = drop.order.iter().map(ToString::to_string).collect();
    side.until("ordem arrastada", |ws| {
        ws.session(H, &id).is_some_and(|s| labels(s) == want)
    });
    // A aba reaberta (a segunda) foi para o topo, no server.
    let first = &side.session(&id).unwrap().tabs[0];
    assert_eq!(Some(&first.window), back.as_ref().map(|(_, w)| w));
    assert_ne!(first.window, created.initial_windows[0].window_id);
}

#[test]
fn icone_pela_pasta_do_processo_via_list_dir() {
    let server = RexServer::start();
    let dir = std::env::temp_dir().join(format!("exodus-side-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
    let mut side = Side::new(&server);
    let control = side.control.clone();
    let created = block_on(control.create_session("dev", vec![sh()])).unwrap();
    let id = created.session_id.clone();
    side.until("aba", |ws| {
        ws.session(H, &id).is_some_and(|s| s.tabs.len() == 1)
    });
    let block = created.initial_windows[0].block_ids[0].clone();
    let cmd = format!("cd '{}' && sleep 30\r", dir.display());
    block_on(control.write(&id, &block, &cmd)).unwrap();
    side.until("ícone de Rust", |ws| {
        ws.session(H, &id)
            .is_some_and(|s| s.tabs[0].detection.icon == "lang.rust")
    });
    let tab = &side.session(&id).unwrap().tabs[0];
    assert_eq!(tab.detection.title, "sleep");
    let _ = std::fs::remove_dir_all(&dir);
}

/// O que o app manda ao fechar a última aba (depois de confirmar):
/// `session.destroy` com `undoable`. O Rex guarda a sessão escondida por
/// cerca de um minuto e o `client.undo_close` a devolve com o mesmo ID, o
/// mesmo bloco e o processo vivo.
#[test]
fn undo_close_desfaz_destroy_com_o_processo_vivo() {
    let server = RexServer::start();
    let mut side = Side::new(&server);
    let control = side.control.clone();
    let created = block_on(control.create_session("dev", vec![sh()])).unwrap();
    let id = created.session_id.clone();
    let block = created.initial_windows[0].block_ids[0].clone();
    block_on(control.attach(&id)).unwrap();
    block_on(control.write(&id, &block, "exec sleep 300\r")).unwrap();
    side.until("sleep", |ws| {
        ws.session(H, &id)
            .is_some_and(|s| s.tabs[0].detection.title == "sleep")
    });
    block_on(net::destroy_session(&control, &id)).unwrap();
    side.until("sessão some", |ws| ws.session(H, &id).is_none());
    let back = block_on(undo_close(&control)).unwrap();
    assert_eq!(back.map(|(s, _)| s), Some(id.clone()));
    side.until("sessão volta com o mesmo bloco e o sleep vivo", |ws| {
        ws.session(H, &id).is_some_and(|s| {
            s.tabs.len() == 1
                && s.tabs[0].block.as_ref() == Some(&block)
                && s.tabs[0].detection.title == "sleep"
        })
    });
}

/// A ordem manual das sessões mora no Rex: `session.move` de um client
/// aparece na lateral do outro (`session_moved`) e na lista relida.
#[test]
fn mover_sessao_sincroniza_com_o_outro_client() {
    let server = RexServer::start();
    let other = block_on(connection::connect(server.endpoint.clone(), None)).unwrap();
    let ids: Vec<SessionId> = ["a", "b", "c"]
        .iter()
        .map(|l| {
            block_on(other.create_session(l, vec![sh()]))
                .unwrap()
                .session_id
        })
        .collect();
    let mut side = Side::new(&server);
    side.until("três sessões", |ws| {
        ws.host(H).is_some_and(|h| h.sessions.len() == 3)
    });
    block_on(other.attach_all(EventScope::All)).unwrap();
    block_on(net::move_session(&other, &ids[2], Some(&ids[0]))).unwrap();
    let want = vec![ids[2].clone(), ids[0].clone(), ids[1].clone()];
    let order = |ws: &Workspace| -> Vec<SessionId> {
        ws.host(H)
            .unwrap()
            .sessions
            .iter()
            .map(|s| s.id.clone())
            .collect()
    };
    side.until("ordem nova pelo evento", |ws| order(ws) == want);
    let mut fresh = Side::new(&server);
    fresh.resync();
    assert_eq!(order(&fresh.ws), want, "lista relida segue o server");
}
