//! Arrastar um painel pelo cabeçalho (multiplexador, fase 4): solto na
//! borda de outro painel, vai para aquele lado (`session.move_block`);
//! no meio, os dois trocam de lugar (`session.swap_blocks`). Enquanto
//! arrasta, o painel de baixo mostra onde ele vai cair. Solto numa aba
//! da lateral da mesma sessão, muda de aba (`session.move_block` aceita
//! âncora em outra janela) e entra à direita do painel focado dela.

use exodus_proto::BlockId;
use gpui::{
    App, AppContext, Bounds, Context, Div, DragMoveEvent, Pixels, Point, StyleRefinement, Styled,
    Window, div, px, relative,
};

use super::Root;
use super::theme::{self, ACCENT};
use crate::workspace::net::{move_block, swap_blocks};
use crate::workspace::{Tab, TabKey, TabKind};

/// O painel sendo arrastado.
#[derive(Debug, Clone)]
pub(super) struct PaneDrag {
    /// A aba.
    pub(super) tab: TabKey,
    /// O bloco.
    pub(super) block: BlockId,
    /// Nome, para o fantasma.
    pub(super) label: gpui::SharedString,
}

/// Onde o painel cai em cima de outro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Zone {
    /// Metade esquerda.
    Left,
    /// Metade direita.
    Right,
    /// Metade de cima.
    Top,
    /// Metade de baixo.
    Bottom,
    /// Meio: troca de lugar.
    Center,
}

/// Fração do meio (em cada eixo) que vale como troca.
const CENTER: f32 = 0.4;

/// A zona do ponto (`x`, `y` em 0..1 do painel): o meio troca; fora
/// dele, a borda mais perto.
#[must_use]
pub(super) fn zone(x: f32, y: f32) -> Zone {
    let lo = (1.0 - CENTER) / 2.0;
    let hi = 1.0 - lo;
    if (lo..=hi).contains(&x) && (lo..=hi).contains(&y) {
        return Zone::Center;
    }
    let edges = [
        (x, Zone::Left),
        (1.0 - x, Zone::Right),
        (y, Zone::Top),
        (1.0 - y, Zone::Bottom),
    ];
    edges
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Zone::Center, |(_, z)| z)
}

/// O bloco da aba que recebe o painel: o focado, se for terminal.
#[must_use]
pub(super) fn tab_block(tab: &Tab) -> Option<BlockId> {
    tab.block
        .clone()
        .filter(|_| matches!(tab.kind, TabKind::Terminal))
}

/// Onde o painel arrastado cai se solto na aba `key` (de bloco `block`):
/// só numa outra janela da mesma sessão.
#[must_use]
pub(super) fn tab_anchor(d: &PaneDrag, key: &TabKey, block: Option<&BlockId>) -> Option<BlockId> {
    let same = d.tab.host == key.host && d.tab.session == key.session;
    let other = d.tab.window != key.window;
    block.filter(|_| same && other).cloned()
}

/// Realce da aba da lateral quando aceita o painel arrastado.
pub(super) fn tab_highlight(
    key: TabKey,
    block: Option<BlockId>,
) -> impl Fn(StyleRefinement, &PaneDrag, &mut Window, &mut App) -> StyleRefinement + 'static {
    move |st, d, _, _| {
        if tab_anchor(d, &key, block.as_ref()).is_some() {
            st.bg(theme::with_alpha(ACCENT >> 8, 0.22))
        } else {
            st
        }
    }
}

/// O realce da zona `zone` de um cartão (azul, por cima dele).
pub(super) fn zone_overlay(zone: Zone) -> Div {
    let half = relative(0.5);
    let area = div()
        .absolute()
        .rounded(px(10.0))
        .bg(theme::with_alpha(ACCENT >> 8, 0.18))
        .border_2()
        .border_color(theme::with_alpha(ACCENT >> 8, 0.7));
    match zone {
        Zone::Left => area.top_1().bottom_1().left_1().w(half),
        Zone::Right => area.top_1().bottom_1().right_1().w(half),
        Zone::Top => area.left_1().right_1().top_1().h(half),
        Zone::Bottom => area.left_1().right_1().bottom_1().h(half),
        Zone::Center => area.inset_1(),
    }
}

fn zone_at(pos: Point<Pixels>, b: Bounds<Pixels>) -> Option<Zone> {
    if !b.contains(&pos) {
        return None;
    }
    let x = f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0);
    let y = f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0);
    Some(zone(x, y))
}

impl Root {
    /// O mouse andou arrastando um painel: atualiza onde ele cairia no
    /// painel `block` (todo cartão ouve; só o de baixo do mouse vale).
    pub(super) fn pane_drag_move(
        &mut self,
        block: &BlockId,
        e: &DragMoveEvent<PaneDrag>,
        cx: &mut Context<Self>,
    ) {
        let source = e.drag(cx).block.clone();
        let here = zone_at(e.event.position, e.bounds).filter(|_| source != *block);
        let now = here.map(|z| (block.clone(), z));
        let mine = self.panes.drop.as_ref().is_some_and(|(b, _)| b == block);
        if now.is_some() && self.panes.drop != now {
            self.panes.drop = now;
            cx.notify();
        } else if now.is_none() && mine {
            self.panes.drop = None;
            cx.notify();
        }
    }

    /// Soltou um painel em cima do painel `target`.
    pub(super) fn drop_pane(&mut self, d: &PaneDrag, target: &BlockId, cx: &mut Context<Self>) {
        let Some((_, zone)) = self.panes.drop.take().filter(|(b, _)| b == target) else {
            return;
        };
        cx.notify();
        if d.block == *target {
            return;
        }
        let Some(control) = self.control(&d.tab.host) else {
            return;
        };
        let session = &d.tab.session;
        let fut: super::panes::Pending = match zone {
            Zone::Center => Box::pin(swap_blocks(&control, session, &d.block, target)),
            Zone::Left | Zone::Right | Zone::Top | Zone::Bottom => {
                let vertical = matches!(zone, Zone::Top | Zone::Bottom);
                let before = matches!(zone, Zone::Left | Zone::Top);
                Box::pin(move_block(
                    &control, session, &d.block, target, vertical, before,
                ))
            }
        };
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "mover o painel falhou");
            }
        })
        .detach();
    }

    /// Soltou um painel numa aba da lateral: vai para a direita do
    /// painel focado dela (sessão diferente ou a própria aba: nada).
    pub(super) fn drop_pane_on_tab(&mut self, d: &PaneDrag, key: &TabKey, cx: &mut Context<Self>) {
        self.panes.drop = None;
        cx.notify();
        let block = self.ws.tab(key).and_then(tab_block);
        let Some(anchor) = tab_anchor(d, key, block.as_ref()) else {
            return;
        };
        let Some(control) = self.control(&d.tab.host) else {
            return;
        };
        let fut = move_block(&control, &d.tab.session, &d.block, &anchor, false, false);
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "mover o painel para outra aba falhou");
            }
        })
        .detach();
    }

    /// O realce de onde o painel arrastado cai em cima de `block`.
    pub(super) fn drop_overlay(&self, block: &BlockId) -> Option<Div> {
        let (_, zone) = self.panes.drop.as_ref().filter(|(b, _)| b == block)?;
        Some(zone_overlay(*zone))
    }

    /// Sem arrasto em andamento, não sobra realce (soltou fora).
    pub(super) fn clear_stale_drop(&mut self, cx: &Context<Self>) {
        if !cx.has_active_drag() {
            self.panes.drop = None;
            self.panel.app_drop = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PaneDrag, Zone, tab_anchor, zone};
    use crate::workspace::TabKey;

    #[test]
    fn meio_troca_e_bordas_movem() {
        assert_eq!(zone(0.5, 0.5), Zone::Center);
        assert_eq!(zone(0.05, 0.5), Zone::Left);
        assert_eq!(zone(0.95, 0.4), Zone::Right);
        assert_eq!(zone(0.5, 0.1), Zone::Top);
        assert_eq!(zone(0.6, 0.9), Zone::Bottom);
        // Canto: a borda mais perto vence.
        assert_eq!(zone(0.1, 0.02), Zone::Top);
    }

    fn key(session: &str, window: &str) -> TabKey {
        TabKey {
            host: "local".into(),
            session: session.into(),
            window: window.into(),
        }
    }

    #[test]
    fn aba_aceita_painel_so_de_outra_janela_da_sessao() {
        let drag = PaneDrag {
            tab: key("session:a", "window:1"),
            block: "block:1".into(),
            label: "zsh".into(),
        };
        let anchor = "block:9".into();
        let other = key("session:a", "window:2");
        assert_eq!(
            tab_anchor(&drag, &other, Some(&anchor)),
            Some(anchor.clone())
        );
        assert_eq!(tab_anchor(&drag, &drag.tab, Some(&anchor)), None);
        assert_eq!(
            tab_anchor(&drag, &key("session:b", "window:2"), Some(&anchor)),
            None
        );
        assert_eq!(tab_anchor(&drag, &other, None), None);
    }
}
