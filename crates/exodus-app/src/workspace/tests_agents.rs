use exodus_core::agents::{BlockKind, HistoryEvent, ManualClock, NotifyKind, Phase};
use exodus_proto::{Event, SessionId, SessionView, WindowId};
use serde_json::json;

use super::order::SortPrefs;
use super::*;

const H: &str = "local";

fn view(windows: &[(&str, &str)]) -> SessionView {
    let windows: Vec<_> = windows
        .iter()
        .map(|(w, b)| json!({ "window_id": w, "label": "", "focused_block_id": b, "layers": [] }))
        .collect();
    serde_json::from_value(json!({
        "revision": 1, "session_id": "session:a", "label": "a",
        "active_window_id": null, "windows": windows,
    }))
    .unwrap()
}

fn setup(windows: &[(&str, &str)]) -> (Workspace, ManualClock) {
    let clock = ManualClock::new(1_000_000);
    let mut ws = Workspace::with_agent_clock(clock.clone());
    ws.add_host(H, "desktop");
    ws.apply_view(H, &view(windows));
    (ws, clock)
}

fn key(w: &str) -> TabKey {
    TabKey {
        host: H.into(),
        session: SessionId("session:a".into()),
        window: WindowId(w.into()),
    }
}

fn ev(block: &str, name: &str, payload: serde_json::Value) -> Event {
    Event::parse(
        &json!({"type": "session_event", "payload": {"session_id": "session:a",
        "event": {"type": "block_event", "payload": {"block_id": block,
        "creator_name": "com.superlogical.terminal", "name": name, "payload": payload}}}}),
    )
}

fn status(block: &str, state: &str, kind: Option<&str>) -> Event {
    ev(
        block,
        "program_status_changed",
        json!({"id": "", "reason": "report", "record": {"state": state, "kind": kind,
            "app": "claude", "msg": "Posso rodar rm?", "updated_at": "now"}}),
    )
}

#[test]
fn blocked_notifica_mostra_motivo_e_sair_retira() {
    let (mut ws, clock) = setup(&[("w1", "b1"), ("w2", "b2")]);
    ws.set_focus(Some(&key("w2")), true);
    ws.apply_event(H, &ev("b1", "pwd_changed", json!({"pwd": "file:///w/app"})));
    ws.apply_event(H, &status("b1", "working", None));
    clock.advance(30_000);
    ws.apply_event(H, &status("b1", "blocked", Some("permission")));
    let tab = ws.tab(&key("w1")).unwrap();
    assert_eq!(tab.agent, Some(AgentState::Blocked));
    assert_eq!(tab.agent_info.kind, Some(BlockKind::Permission));
    assert_eq!(tab.agent_info.msg.as_deref(), Some("Posso rodar rm?"));
    assert_eq!(tab.agent_info.since_ms, Some(1_030_000));
    assert_eq!(tab.agent_info.started_ms, Some(1_000_000));
    let out = ws.take_agent_output();
    assert_eq!(out.notifications.len(), 1);
    assert_eq!(
        out.notifications[0].kind,
        NotifyKind::Blocked(BlockKind::Permission)
    );
    let HistoryEvent::Started(run) = &out.history[0] else {
        panic!("sem início")
    };
    assert_eq!(run.cwd.as_deref(), Some("/w/app"));
    assert_eq!(
        ws.attention_in_session(H, &SessionId("session:a".into())),
        1
    );
    assert_eq!(ws.attention_on_host(H), 1);

    ws.apply_event(H, &status("b1", "working", None));
    let out = ws.take_agent_output();
    assert_eq!(out.withdrawn, vec![key("w1")]);
    assert!(out.notifications.is_empty());
}

#[test]
fn done_fica_ate_ver_com_a_janela_ativa() {
    let (mut ws, _) = setup(&[("w1", "b1")]);
    ws.set_focus(Some(&key("w1")), false);
    ws.apply_event(H, &status("b1", "working", None));
    ws.apply_event(H, &status("b1", "done", None));
    assert_eq!(ws.tab(&key("w1")).unwrap().agent, Some(AgentState::Done));
    let out = ws.take_agent_output();
    assert_eq!(out.notifications[0].kind, NotifyKind::Done);
    assert!(matches!(&out.history[1], HistoryEvent::Finished(r) if r.state == Phase::Done));
    ws.set_focus(Some(&key("w1")), false);
    assert_eq!(ws.tab(&key("w1")).unwrap().agent, Some(AgentState::Done));
    ws.set_focus(Some(&key("w1")), true);
    assert_eq!(ws.tab(&key("w1")).unwrap().agent, None);
    assert_eq!(ws.attention_on_host(H), 0);
}

#[test]
fn bell_e_osc9_notificam_fora_da_vista() {
    let (mut ws, _) = setup(&[("w1", "b1"), ("w2", "b2")]);
    ws.set_focus(Some(&key("w1")), true);
    ws.apply_event(H, &ev("b1", "bell", json!({})));
    ws.apply_event(H, &ev("b2", "bell", json!({})));
    ws.apply_event(
        H,
        &ev(
            "b2",
            "desktop_notification",
            json!({"title": "", "body": "build ok"}),
        ),
    );
    let out = ws.take_agent_output();
    let kinds: Vec<_> = out.notifications.iter().map(|n| n.kind).collect();
    assert_eq!(kinds, vec![NotifyKind::Bell, NotifyKind::Desktop]);
    assert_eq!(out.notifications[1].body, "build ok");
    assert!(!ws.tab(&key("w1")).unwrap().unseen);
    assert!(ws.tab(&key("w2")).unwrap().unseen);
}

#[test]
fn estado_da_abertura_nao_notifica_nem_grava_done_velho() {
    let (mut ws, _) = setup(&[("w1", "b1"), ("w2", "b2")]);
    let rec = |state: &str| {
        serde_json::from_value::<exodus_proto::event::block::ProgramStatusRecord>(
            json!({"state": state, "app": "claude", "updated_at": "now"}),
        )
        .unwrap()
    };
    ws.apply_status(&key("w1"), &[rec("done")]);
    ws.apply_status(&key("w2"), &[rec("blocked")]);
    let out = ws.take_agent_output();
    assert!(out.notifications.is_empty());
    assert_eq!(out.history.len(), 1);
    assert!(matches!(out.history[0], HistoryEvent::Started(_)));
    assert_eq!(ws.tab(&key("w2")).unwrap().agent, Some(AgentState::Blocked));
}

#[test]
fn ctrl_shift_j_percorre_as_bloqueadas_em_volta() {
    let (mut ws, _) = setup(&[("w1", "b1"), ("w2", "b2"), ("w3", "b3"), ("w4", "b4")]);
    for b in ["b2", "b4"] {
        ws.apply_event(H, &status(b, "blocked", Some("question")));
    }
    let prefs = SortPrefs::default();
    assert_eq!(ws.waiting(&prefs), vec![key("w2"), key("w4")]);
    let first = ws.next_waiting(&prefs, None);
    assert_eq!(first, Some(key("w2")));
    let second = ws.next_waiting(&prefs, first.as_ref());
    assert_eq!(second, Some(key("w4")));
    assert_eq!(ws.next_waiting(&prefs, second.as_ref()), Some(key("w2")));
    assert_eq!(ws.next_waiting(&prefs, Some(&key("w3"))), Some(key("w4")));
}

#[test]
fn aba_fechada_encerra_a_execucao_e_retira() {
    let (mut ws, _) = setup(&[("w1", "b1"), ("w2", "b2")]);
    ws.apply_event(H, &status("b1", "blocked", None));
    let _ = ws.take_agent_output();
    let closed = Event::parse(&json!({"type": "session_event", "payload": {
        "session_id": "session:a", "event": {"type": "window_closed",
        "payload": {"window_id": "w1"}}}}));
    ws.apply_event(H, &closed);
    let out = ws.take_agent_output();
    assert_eq!(out.withdrawn, vec![key("w1")]);
    assert!(matches!(&out.history[0], HistoryEvent::Finished(r) if r.ended_ms.is_some()));
}

#[test]
fn bell_e_status_marcam_atencao_ate_ver() {
    let (mut ws, _) = setup(&[("w1", "b1")]);
    ws.apply_event(H, &ev("b1", "bell", json!({})));
    assert!(ws.tab(&key("w1")).unwrap().unseen);
    ws.mark_seen(&key("w1"));
    assert!(!ws.tab(&key("w1")).unwrap().unseen);
    ws.apply_event(H, &status("b1", "blocked", None));
    assert_eq!(ws.tab(&key("w1")).unwrap().agent, Some(AgentState::Blocked));
}
