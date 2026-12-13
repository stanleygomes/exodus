//! Testes da ordem das sessões (a do server, `session.move`) e da
//! releitura do host.

use exodus_core::sort::SortMode;
use exodus_proto::{Event, SessionId, SessionSummary};

use super::order::{SortPrefs, plan_session_drop, session_order};
use super::*;

const H: &str = "local";

#[test]
fn sessoes_seguem_a_ordem_do_server_e_arrastar_vira_session_move() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    let summary = |id: &str, label: &str| SessionSummary {
        session_id: SessionId(id.into()),
        label: label.into(),
    };
    let list = [
        summary("session:c", "beta"),
        summary("session:a", "zeta"),
        summary("session:b", "alpha"),
    ];
    ws.set_sessions(H, &list);
    let ids = |ws: &Workspace| -> Vec<String> {
        ws.host(H)
            .unwrap()
            .sessions
            .iter()
            .map(|s| s.id.to_string())
            .collect()
    };
    assert_eq!(ids(&ws), ["session:c", "session:a", "session:b"]);
    // Outro client moveu: `session_moved` reordena.
    ws.apply_event(
        H,
        &Event::SessionMoved {
            session_id: SessionId("session:b".into()),
            before_session_id: Some(SessionId("session:c".into())),
        },
    );
    assert_eq!(ids(&ws), ["session:b", "session:c", "session:a"]);
    let host = ws.host(H).unwrap();
    let mut prefs = SortPrefs::default();
    assert_eq!(session_order(host, &prefs), vec![0, 1, 2]);
    prefs.sessions = SortMode::Name;
    // Nome: alpha (b), beta (c), zeta (a); arrastar zeta ao topo.
    assert_eq!(session_order(host, &prefs), vec![0, 1, 2]);
    let drop = plan_session_drop(host, &prefs, 2, 0).unwrap();
    let id = |s: &str| SessionId(s.into());
    assert_eq!(drop.moves, vec![(id("session:a"), Some(id("session:b")))]);
    assert!(plan_session_drop(host, &prefs, 1, 1).is_none());
}

#[test]
fn eco_da_acao_local_e_releitura_depois_de_gap() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    let summary = |id: &str| SessionSummary {
        session_id: SessionId(id.into()),
        label: id.into(),
    };
    let id = |s: &str| SessionId(s.into());
    ws.set_sessions(H, &[summary("a"), summary("b"), summary("c")]);
    let ids = |ws: &Workspace| -> Vec<String> {
        ws.host(H)
            .unwrap()
            .sessions
            .iter()
            .map(|s| s.id.to_string())
            .collect()
    };
    // Arraste aplicado na hora; o eco do server (`session_moved`) não
    // move de novo.
    ws.move_session(H, &id("c"), Some(&id("a")));
    assert_eq!(ids(&ws), ["c", "a", "b"]);
    let echo = Event::SessionMoved {
        session_id: id("c"),
        before_session_id: Some(id("a")),
    };
    assert!(ws.apply_event(H, &echo).is_empty());
    assert_eq!(ids(&ws), ["c", "a", "b"]);
    // Eventos perdidos (`Gap`): a lista relida manda, pedindo attach de
    // cada sessão (as novas também).
    let fx = ws.set_sessions(H, &[summary("b"), summary("d"), summary("c")]);
    assert_eq!(ids(&ws), ["b", "d", "c"]);
    assert_eq!(fx.len(), 3);
    assert!(fx.iter().all(|e| matches!(e, Effect::Attach { .. })));
}
