//! Mover o cartão do diff/arquivo (dono, 2026-12-16): arrastar pelo
//! cabeçalho e soltar perto de uma borda da área da aba; o cartão vai
//! para aquele lado dos terminais (direita, esquerda, embaixo ou em
//! cima), salvo em `[panel] card`. Não entra na árvore dos painéis: ela
//! é do Rex, que só guarda terminais.

use exodus_core::config::CardSide;
use gpui::{
    AnyElement, Context, Div, DragMoveEvent, InteractiveElement, IntoElement, ParentElement,
    Styled, div, prelude::FluentBuilder, px, relative,
};

use super::Root;
use super::pane_card::GAP;
use super::theme::{self, ACCENT};

/// O cartão sendo arrastado (o nome do arquivo, para o fantasma).
#[derive(Debug, Clone)]
pub(super) struct CardDrag(pub(super) gpui::SharedString);

/// A borda mais perto do ponto (`x`, `y` em 0..1 da área).
#[must_use]
pub(super) fn edge(x: f32, y: f32) -> CardSide {
    [
        (x, CardSide::Left),
        (1.0 - x, CardSide::Right),
        (y, CardSide::Top),
        (1.0 - y, CardSide::Bottom),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map_or(CardSide::Right, |(_, s)| s)
}

impl Root {
    /// O mouse andou arrastando o cartão por cima da área da aba.
    pub(super) fn card_drag_move(&mut self, e: &DragMoveEvent<CardDrag>, cx: &mut Context<Self>) {
        let b = e.bounds;
        let pos = e.event.position;
        let side = b.contains(&pos).then(|| {
            let x = f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.0);
            let y = f32::from(pos.y - b.origin.y) / f32::from(b.size.height).max(1.0);
            edge(x, y)
        });
        if self.panel.card_drop != side {
            self.panel.card_drop = side;
            cx.notify();
        }
    }

    /// Soltou o cartão: vai para o lado marcado e grava no `config.toml`.
    pub(super) fn drop_card(&mut self, cx: &mut Context<Self>) {
        let Some(side) = self.panel.card_drop.take() else {
            return;
        };
        if self.config.panel.card != side {
            self.live
                .update(cx, |l, cx| l.edit(|c| c.panel.card = side, cx));
        }
        cx.notify();
    }

    /// Onde o cartão cairia (só com arrasto em andamento).
    fn card_drop_overlay(&self, cx: &Context<Self>) -> Option<Div> {
        let side = self.panel.card_drop.filter(|_| cx.has_active_drag())?;
        let half = relative(0.5);
        let area = div()
            .absolute()
            .rounded(px(10.0))
            .bg(theme::with_alpha(ACCENT >> 8, 0.18))
            .border_2()
            .border_color(theme::with_alpha(ACCENT >> 8, 0.7));
        Some(match side {
            CardSide::Left => area.top_0().bottom_0().left_0().w(half),
            CardSide::Right => area.top_0().bottom_0().right_0().w(half),
            CardSide::Top => area.left_0().right_0().top_0().h(half),
            CardSide::Bottom => area.left_0().right_0().bottom_0().h(half),
        })
    }

    /// Os terminais e o cartão no lado do `config` (maximizado, só o
    /// cartão). A área toda recebe o arrasto do cartão.
    pub(super) fn arrange_card(
        &self,
        tree: AnyElement,
        card: AnyElement,
        zoomed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let slot = |child: AnyElement| {
            div()
                .flex()
                .flex_basis(px(0.0))
                .flex_grow(1.0)
                .min_w_0()
                .min_h_0()
                .child(child)
                .into_any_element()
        };
        let side = self.config.panel.card;
        let column = matches!(side, CardSide::Top | CardSide::Bottom);
        let card_first = matches!(side, CardSide::Left | CardSide::Top);
        let gap = div()
            .flex_none()
            .when(column, |d| d.h(px(GAP)))
            .when(!column, |d| d.w(px(GAP)));
        let mut parts = vec![slot(card)];
        if !zoomed {
            parts.push(gap.into_any_element());
            parts.push(slot(tree));
        }
        if !card_first {
            parts.reverse();
        }
        div()
            .id("card-area")
            .size_full()
            .relative()
            .flex()
            .when(column, gpui::Styled::flex_col)
            .on_drag_move::<CardDrag>(cx.listener(|r, e, _, cx| r.card_drag_move(e, cx)))
            .on_drop(cx.listener(|r, _: &CardDrag, _, cx| r.drop_card(cx)))
            .children(parts)
            .children(self.card_drop_overlay(cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{CardSide, edge};

    #[test]
    fn borda_mais_perto() {
        assert_eq!(edge(0.1, 0.5), CardSide::Left);
        assert_eq!(edge(0.95, 0.4), CardSide::Right);
        assert_eq!(edge(0.5, 0.05), CardSide::Top);
        assert_eq!(edge(0.45, 0.9), CardSide::Bottom);
    }
}
