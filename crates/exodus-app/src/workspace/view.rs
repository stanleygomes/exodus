//! Aplicar uma view do Rex às abas de uma sessão, mantendo o que já se
//! sabia de cada aba e as abas locais (editor).

use exodus_proto::{BlockId, SessionSummary, SessionView, WindowView};

use super::icons::IconState;
use super::{Effect, Session, Tab, TabKind};

fn new_tab(window: &WindowView, block: Option<BlockId>, icons: &mut IconState, host: &str) -> Tab {
    let mut tab = Tab {
        window: window
            .window_id
            .clone()
            .unwrap_or_else(|| exodus_proto::WindowId(String::new())),
        label: window.label.clone(),
        kind: TabKind::Terminal,
        block,
        title: String::new(),
        cwd: None,
        home: None,
        process: None,
        app: None,
        agent: None,
        unseen: false,
        last_activity_ms: None,
        agent_info: super::AgentInfo::default(),
        detection: placeholder_detection(),
    };
    tab.detection = icons.detect(host, &tab).0;
    tab
}

fn placeholder_detection() -> exodus_core::detect::Detection {
    exodus_core::detect::Detection {
        icon: "terminal",
        color: exodus_core::detect::color_of("terminal").unwrap_or(0x2B2B2B),
        title: "terminal".into(),
        path: String::new(),
        source: exodus_core::detect::Source::Terminal,
    }
}

/// Bloco que recebe digitação na janela (ou o primeiro).
fn focused_block(window: &WindowView) -> Option<BlockId> {
    window.focused_block_id.clone().or_else(|| {
        window
            .layers
            .iter()
            .flat_map(|l| l.blocks.iter())
            .find_map(|b| b.block_id.clone())
    })
}

pub(super) fn empty_session(summary: &SessionSummary) -> Session {
    Session {
        id: summary.session_id.clone(),
        label: summary.label.clone(),
        revision: 0,
        active_window: None,
        tabs: Vec::new(),
        collapsed: false,
    }
}

/// Refaz as abas na ordem da view, mantendo o que já se sabia de cada uma.
pub(super) fn rebuild_tabs(
    session: &mut Session,
    view: &SessionView,
    icons: &mut IconState,
    host: &str,
) -> Vec<Effect> {
    let mut old = std::mem::take(&mut session.tabs);
    let locals = take_local_tabs(&mut old);
    let mut effects = Vec::new();
    for window in &view.windows {
        let Some(id) = &window.window_id else {
            continue;
        };
        let block = focused_block(window);
        let reused = old
            .iter()
            .position(|t| t.window == *id)
            .map(|i| old.remove(i));
        let tab = match reused {
            Some(mut t) if t.block == block => {
                t.label.clone_from(&window.label);
                t
            }
            _ => {
                if let Some(b) = &block {
                    effects.push(Effect::FetchInfo {
                        host: host.to_owned(),
                        session: session.id.clone(),
                        block: b.clone(),
                    });
                }
                new_tab(window, block, icons, host)
            }
        };
        session.tabs.push(tab);
    }
    for (pos, tab) in locals {
        session.tabs.insert(pos.min(session.tabs.len()), tab);
    }
    effects
}

/// Tira as abas locais (editor), que não estão na view do Rex, com a
/// posição de cada uma: voltam para o mesmo lugar depois.
fn take_local_tabs(tabs: &mut Vec<Tab>) -> Vec<(usize, Tab)> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut pos = 0;
    while i < tabs.len() {
        if matches!(tabs[i].kind, TabKind::Editor { .. }) {
            out.push((pos, tabs.remove(i)));
        } else {
            i += 1;
        }
        pos += 1;
    }
    out
}
