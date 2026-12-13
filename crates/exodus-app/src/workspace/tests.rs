use exodus_core::sort::SortMode;
use exodus_proto::{Event, SessionId, SessionSummary, SessionView, WindowId};
use serde_json::json;

use super::order::{
    SortPrefs, moves_for, plan_session_drop, plan_tab_drop, session_order, tab_order,
};
use super::*;

const H: &str = "local";

fn view(session: &str, rev: u64, windows: &[(&str, &str)]) -> SessionView {
    let windows: Vec<_> = windows
        .iter()
        .map(|(w, b)| json!({ "window_id": w, "label": "", "focused_block_id": b, "layers": [] }))
        .collect();
    serde_json::from_value(json!({
        "revision": rev, "session_id": session, "label": session,
        "active_window_id": null, "windows": windows,
    }))
    .unwrap()
}

fn ws_with(windows: &[(&str, &str)]) -> Workspace {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    ws.apply_view(H, &view("session:a", 1, windows));
    ws
}

fn key(window: &str) -> TabKey {
    TabKey {
        host: H.into(),
        session: SessionId("session:a".into()),
        window: WindowId(window.into()),
    }
}

fn session(ws: &Workspace) -> &Session {
    ws.session(H, &SessionId("session:a".into())).unwrap()
}

#[test]
fn view_cria_abas_e_pede_dados_dos_blocos() {
    let mut ws = Workspace::new();
    ws.add_host(H, "desktop");
    let fx = ws.apply_view(
        H,
        &view(
            "session:a",
            1,
            &[("window:1", "block:1"), ("window:2", "block:2")],
        ),
    );
    assert_eq!(fx.len(), 2);
    assert!(matches!(&fx[0], Effect::FetchInfo { block, .. } if block.as_str() == "block:1"));
    assert_eq!(session(&ws).tabs.len(), 2);
    // A mesma view de novo não pede nada; view velha é ignorada.
    assert!(
        ws.apply_view(
            H,
            &view(
                "session:a",
                1,
                &[("window:1", "block:1"), ("window:2", "block:2")]
            )
        )
        .is_empty()
    );
    ws.apply_view(H, &view("session:a", 0, &[]));
    assert_eq!(session(&ws).tabs.len(), 2);
}

#[test]
fn eventos_de_janela_e_sessao() {
    let mut ws = ws_with(&[("window:1", "block:1"), ("window:2", "block:2")]);
    let closed: Event = Event::parse(&json!({"type": "session_event", "payload": {
        "session_id": "session:a", "event": {"type": "window_closed", "payload": {"window_id": "window:1"}}}}));
    let fx = ws.apply_event(H, &closed);
    assert_eq!(session(&ws).tabs.len(), 1);
    assert!(matches!(fx[0], Effect::FetchView { .. }));
    let created = Event::SessionCreated {
        session: SessionSummary {
            session_id: SessionId("session:b".into()),
            label: "b".into(),
        },
    };
    assert!(matches!(
        ws.apply_event(H, &created)[0],
        Effect::Attach { .. }
    ));
    assert_eq!(ws.host(H).unwrap().sessions.len(), 2);
    let gone = Event::SessionDestroyed {
        session_id: SessionId("session:b".into()),
    };
    ws.apply_event(H, &gone);
    assert_eq!(ws.host(H).unwrap().sessions.len(), 1);
}

fn block_event(block: &str, name: &str, payload: serde_json::Value) -> Event {
    Event::parse(
        &json!({"type": "session_event", "payload": {"session_id": "session:a",
        "event": {"type": "block_event", "payload": {"block_id": block,
        "creator_name": "com.superlogical.terminal", "name": name, "payload": payload}}}}),
    )
}

#[test]
fn processo_e_pasta_mudam_o_icone() {
    let mut ws = ws_with(&[("window:1", "block:1")]);
    let ev = block_event(
        "block:1",
        "process_changed",
        json!({"generation": 1,
        "foreground": {"pid": 9, "name": "claude", "cwd": "/srv/app"}}),
    );
    ws.apply_event(H, &ev);
    let tab = ws.tab(&key("window:1")).unwrap();
    assert_eq!(tab.detection.icon, "agent.claude");
    assert_eq!(tab.detection.title, "Claude Code");
    // Shell numa pasta Rust: pede a listagem e, quando chega, vira Rust.
    let ev = block_event(
        "block:1",
        "process_changed",
        json!({"generation": 2,
        "foreground": {"pid": 8, "name": "zsh"}}),
    );
    ws.apply_event(H, &ev);
    let ev = block_event(
        "block:1",
        "pwd_changed",
        json!({"pwd": "file://box/srv/my%20crate"}),
    );
    let fx = ws.apply_event(H, &ev);
    assert!(matches!(&fx[..], [Effect::ListDir { path, .. }] if path == "/srv/my crate"));
    assert_eq!(ws.tab(&key("window:1")).unwrap().detection.icon, "terminal");
    let items = vec![exodus_core::detect::DirItem::file("Cargo.toml")];
    ws.apply_listing(H, "/srv/my crate", Some(items));
    let tab = ws.tab(&key("window:1")).unwrap();
    assert_eq!(
        (tab.detection.icon, tab.detection.title.as_str()),
        ("lang.rust", "zsh")
    );
}

#[test]
fn icone_da_pasta_atualiza_e_falha_nao_fica_no_cache() {
    use exodus_core::detect::DirItem;
    let mut ws = ws_with(&[("window:1", "block:1")]);
    let zsh = |generation: u64| {
        block_event(
            "block:1",
            "process_changed",
            json!({"generation": generation,
            "foreground": {"pid": 8, "name": "zsh", "cwd": "/srv/x"}}),
        )
    };
    let list = |fx: &[Effect]| matches!(fx, [Effect::ListDir { path, .. }] if path == "/srv/x");
    assert!(list(&ws.apply_event(H, &zsh(1))));
    // Falhou: nada no cache e o próximo evento pede de novo.
    assert!(ws.apply_listing(H, "/srv/x", None).is_empty());
    assert!(list(&ws.apply_event(H, &zsh(2))));
    ws.apply_listing(H, "/srv/x", Some(vec![]));
    assert_eq!(ws.tab(&key("window:1")).unwrap().detection.icon, "terminal");
    // `cargo init` rodou: o processo mudou, a pasta é relida (o ícone
    // velho vale até a resposta) e vira Rust.
    assert!(list(&ws.apply_event(H, &zsh(3))));
    assert_eq!(ws.tab(&key("window:1")).unwrap().detection.icon, "terminal");
    ws.apply_listing(H, "/srv/x", Some(vec![DirItem::file("Cargo.toml")]));
    assert_eq!(
        ws.tab(&key("window:1")).unwrap().detection.icon,
        "lang.rust"
    );
    // Pedido que não saiu (sem conexão) é liberado.
    assert!(list(&ws.apply_event(H, &zsh(4))));
    ws.list_dropped(H, "/srv/x");
    assert!(list(&ws.apply_event(H, &zsh(5))));
}

#[test]
fn bell_e_status_marcam_atencao_ate_ver() {
    let mut ws = ws_with(&[("window:1", "block:1")]);
    ws.apply_event(H, &block_event("block:1", "bell", json!({})));
    assert!(ws.tab(&key("window:1")).unwrap().unseen);
    ws.mark_seen(&key("window:1"));
    assert!(!ws.tab(&key("window:1")).unwrap().unseen);
    let ev = block_event(
        "block:1",
        "program_status_changed",
        json!({"id": "x",
        "record": {"state": "blocked", "updated_at": "now"}, "reason": "set"}),
    );
    ws.apply_event(H, &ev);
    assert_eq!(
        ws.tab(&key("window:1")).unwrap().agent,
        Some(AgentState::Blocked)
    );
}

#[test]
fn ordena_abas_por_nome_natural_e_arrastar_adota_a_vista() {
    let mut ws = ws_with(&[("window:1", "b1"), ("window:2", "b2"), ("window:3", "b3")]);
    for (w, title) in [
        ("window:1", "api-10"),
        ("window:2", "Api-2"),
        ("window:3", "web"),
    ] {
        let s = ws.session_mut(H, &SessionId("session:a".into())).unwrap();
        s.tabs
            .iter_mut()
            .find(|t| t.window.as_str() == w)
            .unwrap()
            .label = title.into();
    }
    let s = session(&ws);
    assert_eq!(tab_order(s, SortMode::Name), vec![1, 0, 2]);
    // Em Nome, arrastar "web" (posição 2) para o topo: a ordem da tela vira
    // a manual, com "web" na frente.
    let drop = plan_tab_drop(s, SortMode::Name, 2, 0).unwrap();
    let names: Vec<&str> = drop.order.iter().map(WindowId::as_str).collect();
    assert_eq!(names, ["window:3", "window:2", "window:1"]);
    assert!(!drop.moves.is_empty());
    // Manual, um item só: um move_window.
    let drop = plan_tab_drop(s, SortMode::Manual, 0, 2).unwrap();
    assert_eq!(drop.moves, vec![(WindowId("window:1".into()), None)]);
    assert!(plan_tab_drop(s, SortMode::Manual, 1, 1).is_none());
}

#[test]
fn moves_minimos() {
    assert!(moves_for(&[1, 2, 3], &[1, 2, 3]).is_empty());
    assert_eq!(moves_for(&[1, 2, 3], &[2, 1, 3]), vec![(2, Some(1))]);
    assert_eq!(
        moves_for(&[1, 2, 3], &[3, 2, 1]),
        vec![(3, None), (2, None), (1, None)]
    );
}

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
fn busca_acha_aba_e_sessao_e_volta_a_chave() {
    let mut ws = ws_with(&[("window:1", "block:1")]);
    ws.apply_title(&key("window:1"), "deploy da api");
    let hits = find::index(&ws).search("deploy", 10).tabs_and_sessions;
    assert_eq!(
        find::Target::decode(&hits[0].id),
        Some(find::Target::Tab(key("window:1")))
    );
    let hits = find::index(&ws).search("session:a", 10).tabs_and_sessions;
    assert!(hits.iter().any(|h| matches!(
        find::Target::decode(&h.id),
        Some(find::Target::Session { .. })
    )));
}

#[test]
fn sigla_e_contraste_do_icone() {
    let g = icons::glyph("terminal", 0x2B2B2B);
    assert_eq!(g.text, ">_");
    assert_eq!(icons::glyph("lang.bun", 0xFBF0DF).fg, 0x1A1A1A);
    assert_eq!(icons::glyph("lang.elixir", 0x4B275F).text, "El");
}

#[test]
fn aba_local_de_editor_sobrevive_a_view_e_nao_vai_ao_server() {
    let mut ws = ws_with(&[("window:1", "b1"), ("window:2", "b2")]);
    let s = ws.session_mut(H, &SessionId("session:a".into())).unwrap();
    let mut editor = s.tabs[0].clone();
    editor.window = WindowId(format!("{LOCAL_PREFIX}editor:1"));
    editor.kind = TabKind::Editor {
        path: "/tmp/a.rs".into(),
    };
    editor.block = None;
    s.tabs.insert(1, editor);
    ws.apply_view(
        H,
        &view("session:a", 2, &[("window:2", "b2"), ("window:1", "b1")]),
    );
    let ids: Vec<&str> = session(&ws)
        .tabs
        .iter()
        .map(|t| t.window.as_str())
        .collect();
    assert_eq!(ids, ["window:2", "local:editor:1", "window:1"]);
    assert!(key("local:editor:1").is_local() && !key("window:1").is_local());
    // Arrastar o editor para o fim só reordena localmente: nenhum
    // move_window para ele.
    let drop = plan_tab_drop(session(&ws), SortMode::Manual, 1, 2);
    assert!(drop.is_none_or(|d| {
        d.moves
            .iter()
            .all(|(w, _)| !w.as_str().starts_with(LOCAL_PREFIX))
    }));
}

#[test]
fn salvar_a_ordenacao_preserva_edicoes_a_mao_no_config() {
    use exodus_core::config::{Config, Paths};
    let dir = std::env::temp_dir().join(format!("exodus-sort-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = Paths::under(&dir);
    let mut config = Config::load(&paths).unwrap().config;
    std::fs::create_dir_all(paths.config_dir()).unwrap();
    let hand = "[terminal]\nfont_size = 18.0\n\n[keybindings]\n\"ctrl+alt+t\" = \"tab.new\"\n";
    std::fs::write(paths.config_file(), hand).unwrap();
    let prefs = SortPrefs {
        tabs: SortMode::Name,
        ..SortPrefs::default()
    };
    prefs.save(&mut config, &paths).unwrap();
    let text = std::fs::read_to_string(paths.config_file()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(text.contains("font_size = 18.0"), "{text}");
    assert!(text.contains("\"ctrl+alt+t\" = \"tab.new\""), "{text}");
    let loaded = Config::parse(&text).unwrap().config;
    assert_eq!(SortPrefs::from_config(&loaded.sessions), prefs);
}

#[test]
fn arrastar_aba_aplica_a_ordem_antes_do_server() {
    let mut ws = ws_with(&[("window:1", "block:1"), ("window:2", "block:2")]);
    ws.apply_title(&key("window:1"), "zeta");
    ws.apply_title(&key("window:2"), "alpha");
    let drop = plan_tab_drop(session(&ws), SortMode::Manual, 1, 0).unwrap();
    let id = SessionId("session:a".into());
    ws.reorder_tabs(H, &id, &drop.order);
    let now: Vec<&str> = session(&ws)
        .tabs
        .iter()
        .map(|t| t.window.as_str())
        .collect();
    assert_eq!(now, ["window:2", "window:1"]);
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
