//! Arrastar um painel pelo cabeçalho (multiplexador, fase 4): solto na
//! borda de outro painel, vai para aquele lado (`session.move_block`);
//! no meio, os dois trocam de lugar (`session.swap_blocks`). Enquanto
//! arrasta, o painel de baixo mostra onde ele vai cair.

use exodus_proto::BlockId;
use gpui::{
    AppContext, Bounds, Context, Div, DragMoveEvent, Pixels, Point, Styled, div, px, relative,
};

use super::Root;
use super::theme::{self, ACCENT};
use crate::workspace::TabKey;
use crate::workspace::net::{move_block, swap_blocks};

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

    /// O realce de onde o painel arrastado cai em cima de `block`.
    pub(super) fn drop_overlay(&self, block: &BlockId) -> Option<Div> {
        let (_, zone) = self.panes.drop.as_ref().filter(|(b, _)| b == block)?;
        let half = relative(0.5);
        let area = div()
            .absolute()
            .rounded(px(10.0))
            .bg(theme::with_alpha(ACCENT >> 8, 0.18))
            .border_2()
            .border_color(theme::with_alpha(ACCENT >> 8, 0.7));
        let area = match zone {
            Zone::Left => area.top_1().bottom_1().left_1().w(half),
            Zone::Right => area.top_1().bottom_1().right_1().w(half),
            Zone::Top => area.left_1().right_1().top_1().h(half),
            Zone::Bottom => area.left_1().right_1().bottom_1().h(half),
            Zone::Center => area.inset_1(),
        };
        Some(area)
    }

    /// Sem arrasto em andamento, não sobra realce (soltou fora).
    pub(super) fn clear_stale_drop(&mut self, cx: &Context<Self>) {
        if self.panes.drop.is_some() && !cx.has_active_drag() {
            self.panes.drop = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Zone, zone};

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
}
