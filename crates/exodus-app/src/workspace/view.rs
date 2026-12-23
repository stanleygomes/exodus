//! Aplicar uma view do Rex às abas de uma sessão, mantendo o que já se
//! sabia de cada aba e as abas locais (editor).

use exodus_proto::{BlockId, SessionId, SessionSummary, SessionView, WindowView};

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
        panes: Vec::new(),
        focus_pos: 0,
        layout: None,
        zoomed: None,
        agent_title: None,
    };
    tab.detection = icons.detect(host, &tab).0;
    tab
}

fn placeholder_detection() -> exodus_core::detect::Detection {
    exodus_core::detect::Detection {
        icon: "terminal",
        color: exodus_core::detect::color_of("terminal").unwrap_or(0x2B2B2B), // no-theme: cor do ícone
        title: "terminal".into(),
        path: String::new(),
        source: exodus_core::detect::Source::Terminal,
    }
}

/// A árvore de painéis da camada `tiled` (a primeira, se nenhuma disser).
fn tiled_layout(window: &WindowView) -> Option<super::layout::PaneLayout> {
    let layer = window
        .layers
        .iter()
        .find(|l| l.kind == "tiled")
        .or_else(|| window.layers.first())?;
    super::layout::PaneLayout::from_node(layer.layout.as_ref()?)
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
        let (mut tab, pool) = match reused {
            Some(mut t) if t.block == block => {
                t.label.clone_from(&window.label);
                let pool = std::mem::take(&mut t.panes);
                (t, pool)
            }
            other => {
                let mut pool = Vec::new();
                if let Some(mut t) = other {
                    // O foco mudou de painel: a aba de antes vira painel.
                    pool.append(&mut t.panes);
                    pool.push(t);
                }
                if let Some(b) = &block {
                    effects.push(fetch_info(host, &session.id, b));
                }
                let promoted = pool
                    .iter()
                    .position(|p| p.block == block)
                    .map(|i| pool.remove(i));
                let tab = promoted.map_or_else(
                    || new_tab(window, block.clone(), icons, host),
                    |mut p| {
                        p.label.clone_from(&window.label);
                        p
                    },
                );
                (tab, pool)
            }
        };
        let ctx = PaneCtx {
            window,
            icons,
            host,
            session: &session.id,
        };
        sync_panes(&mut tab, pool, ctx, &mut effects);
        tab.layout = tiled_layout(window);
        tab.zoomed = window.zoomed_block_id.clone();
        session.tabs.push(tab);
    }
    for (pos, tab) in locals {
        session.tabs.insert(pos.min(session.tabs.len()), tab);
    }
    effects
}

fn fetch_info(host: &str, session: &SessionId, block: &BlockId) -> Effect {
    Effect::FetchInfo {
        host: host.to_owned(),
        session: session.clone(),
        block: block.clone(),
    }
}

/// Onde os painéis de uma janela nascem.
struct PaneCtx<'a> {
    window: &'a WindowView,
    icons: &'a mut IconState,
    host: &'a str,
    session: &'a SessionId,
}

/// Os outros blocos da janela (fora o focado), na ordem do layout, e a
/// posição do focado entre eles.
fn other_blocks(window: &WindowView, focused: Option<&BlockId>) -> (Vec<BlockId>, usize) {
    let all: Vec<BlockId> = window
        .layers
        .iter()
        .flat_map(|l| l.blocks.iter())
        .filter_map(|b| b.block_id.clone())
        .collect();
    let pos = all.iter().position(|b| Some(b) == focused).unwrap_or(0);
    let others = all.into_iter().filter(|b| Some(b) != focused).collect();
    (others, pos)
}

/// Põe os painéis da aba em dia com a janela: o que já se sabia de cada
/// bloco (`pool`) fica; bloco novo nasce e pede os dados dele.
fn sync_panes(tab: &mut Tab, mut pool: Vec<Tab>, ctx: PaneCtx<'_>, effects: &mut Vec<Effect>) {
    let (blocks, focus_pos) = other_blocks(ctx.window, tab.block.as_ref());
    tab.focus_pos = focus_pos;
    tab.panes = blocks
        .into_iter()
        .map(|b| {
            let known = pool
                .iter()
                .position(|p| p.block.as_ref() == Some(&b))
                .map(|i| pool.remove(i));
            known.unwrap_or_else(|| {
                effects.push(fetch_info(ctx.host, ctx.session, &b));
                new_tab(ctx.window, Some(b), ctx.icons, ctx.host)
            })
        })
        .map(|mut p| {
            p.panes.clear();
            p.layout = None;
            p.zoomed = None;
            p
        })
        .collect();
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
