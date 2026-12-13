//! Abas de editor quando a sessão some (destruída, fora da lista, host
//! removido): nunca vão embora junto.

use exodus_proto::{Event, SessionId, SessionSummary};

use super::editors::{editor_id, editor_tab};
use super::*;
use crate::editor::saved;

const H: &str = "local";

fn summary(id: &str) -> SessionSummary {
    SessionSummary {
        session_id: SessionId(id.into()),
        label: id.into(),
    }
}

/// Host com as sessões `ids` e uma aba de editor modificada na primeira.
fn with_editor(ids: &[&str]) -> (Workspace, TabKey) {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    let list: Vec<SessionSummary> = ids.iter().map(|i| summary(i)).collect();
    ws.set_sessions(H, &list);
    let tab = editor_tab(editor_id(1), "/tmp/x/a.rs", None);
    let key = ws
        .add_editor(H, &SessionId(ids[0].into()), tab, None)
        .unwrap();
    assert!(ws.set_modified(&key, true));
    (ws, key)
}

fn session_of_editor(ws: &Workspace) -> Option<String> {
    ws.editors().first().map(|(k, ..)| k.session.to_string())
}

#[test]
fn sessao_destruida_passa_a_aba_de_editor_para_outra_do_host() {
    let (mut ws, _) = with_editor(&["session:a", "session:b"]);
    ws.apply_event(
        H,
        &Event::SessionDestroyed {
            session_id: SessionId("session:a".into()),
        },
    );
    assert_eq!(session_of_editor(&ws).as_deref(), Some("session:b"));
    let modified = ws
        .editors()
        .first()
        .and_then(|(k, ..)| ws.tab(k).map(|t| t.kind.clone()));
    assert!(
        matches!(modified, Some(TabKind::Editor { modified: true, .. })),
        "segue com o ●"
    );
}

#[test]
fn sessao_fora_da_lista_passa_a_aba_para_a_que_fica() {
    let (mut ws, _) = with_editor(&["session:a", "session:b"]);
    ws.set_sessions(H, &[summary("session:b")]);
    assert_eq!(session_of_editor(&ws).as_deref(), Some("session:b"));
}

#[test]
fn sem_outra_sessao_a_aba_espera_e_continua_na_lista_gravada() {
    let (mut ws, key) = with_editor(&["session:a"]);
    ws.apply_event(
        H,
        &Event::SessionDestroyed {
            session_id: SessionId("session:a".into()),
        },
    );
    assert!(ws.editors().is_empty());
    let waiting: Vec<_> = ws
        .stranded()
        .map(|(k, p)| (k.clone(), p.to_owned()))
        .collect();
    assert_eq!(waiting, [(key, "/tmp/x/a.rs".to_owned())]);
    let snap = saved::snapshot(&ws, &saved::stranded(&ws, &[]), |_| None, &[]);
    assert_eq!(snap.len(), 1, "o snapshot não apaga a aba do editors.json");
    assert_eq!(snap[0].path, "/tmp/x/a.rs");
    // Uma sessão nova do host recebe a aba.
    ws.set_sessions(H, &[summary("session:c")]);
    assert!(ws.place_stranded());
    assert_eq!(session_of_editor(&ws).as_deref(), Some("session:c"));
    assert_eq!(ws.stranded().count(), 0);
}

#[test]
fn host_removido_deixa_a_aba_esperando_sem_ir_para_outro_host() {
    let (mut ws, _) = with_editor(&["session:a"]);
    ws.add_host("remoto", "remoto");
    ws.set_sessions("remoto", &[summary("session:r")]);
    ws.remove_host(H);
    assert!(!ws.place_stranded(), "o caminho é do host de origem");
    assert_eq!(ws.stranded().count(), 1);
}
