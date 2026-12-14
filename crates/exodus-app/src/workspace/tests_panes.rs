use exodus_proto::{Event, SessionId, SessionView};
use serde_json::json;

use super::*;

const H: &str = "local";

/// Uma janela `w1` com os blocos `blocks`, focada em `focus`.
fn view(rev: u64, focus: &str, blocks: &[&str]) -> SessionView {
    let blocks: Vec<_> = blocks.iter().map(|b| json!({ "block_id": b })).collect();
    serde_json::from_value(json!({
        "revision": rev, "session_id": "session:a", "label": "a",
        "active_window_id": "w1", "windows": [{ "window_id": "w1", "label": "",
        "focused_block_id": focus, "layers": [{ "kind": "tiled", "blocks": blocks }] }],
    }))
    .unwrap()
}

fn tab(ws: &Workspace) -> &Tab {
    &ws.session(H, &SessionId("session:a".into())).unwrap().tabs[0]
}

fn ev(block: &str, name: &str, payload: serde_json::Value) -> Event {
    Event::parse(
        &json!({"type": "session_event", "payload": {"session_id": "session:a",
        "event": {"type": "block_event", "payload": {"block_id": block,
        "creator_name": "com.superlogical.terminal", "name": name, "payload": payload}}}}),
    )
}

fn blocks(t: &Tab) -> Vec<&str> {
    t.panes
        .iter()
        .filter_map(|p| p.block.as_ref().map(|b| b.as_str()))
        .collect()
}

#[test]
fn split_vira_painel_com_dados_e_icone_proprios() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    let fx = ws.apply_view(H, &view(1, "b2", &["b1", "b2"]));
    let asked: Vec<_> = fx
        .iter()
        .filter_map(|e| match e {
            Effect::FetchInfo { block, .. } => Some(block.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(asked, ["b2", "b1"], "o focado e o outro painel");
    assert_eq!(tab(&ws).block.as_ref().map(|b| b.as_str()), Some("b2"));
    assert_eq!(blocks(tab(&ws)), ["b1"]);
    // O agente no outro painel muda o ícone dele, não o da aba.
    let status = json!({"id": "", "reason": "report", "record": {"state": "working",
        "app": "claude", "updated_at": "now"}});
    ws.apply_event(H, &ev("b1", "program_status_changed", status));
    assert_eq!(tab(&ws).panes[0].detection.icon, "agent.claude");
    assert_ne!(tab(&ws).detection.icon, "agent.claude");
}

#[test]
fn foco_troca_de_painel_e_fechar_o_split_some() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    ws.apply_view(H, &view(1, "b2", &["b1", "b2"]));
    ws.apply_event(H, &ev("b1", "title_changed", json!({"title": "vim"})));
    ws.apply_view(H, &view(2, "b1", &["b1", "b2"]));
    assert_eq!(tab(&ws).block.as_ref().map(|b| b.as_str()), Some("b1"));
    assert_eq!(tab(&ws).title, "vim", "o painel promovido traz o que sabia");
    assert_eq!(blocks(tab(&ws)), ["b2"]);
    ws.apply_view(H, &view(3, "b1", &["b1"]));
    assert!(tab(&ws).panes.is_empty());
}

fn layout(t: &Tab) -> Vec<&str> {
    t.layout_panes()
        .iter()
        .filter_map(|p| p.block.as_ref().map(|b| b.as_str()))
        .collect()
}

#[test]
fn ordem_do_layout_nao_pula_quando_o_foco_muda() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    ws.apply_view(H, &view(1, "b2", &["b1", "b2", "b3"]));
    assert_eq!(layout(tab(&ws)), ["b1", "b2", "b3"]);
    ws.apply_view(H, &view(2, "b3", &["b1", "b2", "b3"]));
    assert_eq!(layout(tab(&ws)), ["b1", "b2", "b3"]);
    ws.apply_view(H, &view(3, "b1", &["b1"]));
    assert_eq!(layout(tab(&ws)), ["b1"]);
}

#[test]
fn titulo_do_antigravity_vira_o_nome_e_some_com_o_processo() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    ws.apply_view(H, &view(1, "b1", &["b1", "b2"]));
    let agy = json!({"generation": 1, "foreground": {"pid": 42, "name": "agy"}});
    ws.apply_event(H, &ev("b2", "process_changed", agy));
    let panes = ws.antigravity_panes(H);
    assert_eq!(panes.len(), 1);
    assert_eq!((panes[0].0.as_str(), panes[0].1), ("b2", 42));
    let title = (panes[0].0.clone(), "S3 Sandbox Migration".to_owned());
    assert!(ws.set_agent_titles(H, std::slice::from_ref(&title)));
    assert!(!ws.set_agent_titles(H, &[title]), "igual não muda nada");
    assert_eq!(
        crate::workspace::order::display_name(&tab(&ws).panes[0]),
        "S3 Sandbox Migration"
    );
    assert!(ws.set_agent_titles(H, &[]));
    assert_eq!(tab(&ws).panes[0].agent_title, None);
}
