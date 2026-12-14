//! Barra de painéis no topo do cartão (dono, 2026-12-14; ref: Orca): os
//! painéis da aba ativa como abas acima do terminal, na ordem do layout.
//! Clique foca o painel (`session.focus_block`), como no menu do ícone
//! empilhado, e o terminal passa a ser o dele. Aba de editor não tem.

use crate::press::Press;
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::badge::sized_badge;
use super::theme::{self, BORDER, HOVER, SELECTED, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::order::display_name;
use crate::workspace::{Tab, TabKind};

/// Altura da barra.
const BAR_H: f32 = 34.0;
/// Altura da aba.
const ITEM_H: f32 = 26.0;
/// Altura do ícone.
const ICON: f32 = 14.0;
/// Largura máxima da aba.
const ITEM_MAX: f32 = 220.0;

impl Root {
    /// A barra da aba ativa, se for terminal.
    pub(super) fn pane_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let key = self.active.clone()?;
        let tab = self.ws.tab(&key)?;
        if !matches!(tab.kind, TabKind::Terminal) {
            return None;
        }
        let items: Vec<AnyElement> = tab
            .layout_panes()
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| pane_item(p, i, tab, &key, cx))
            .collect();
        Some(
            div()
                .id("pane-strip")
                .flex_none()
                .h(px(BAR_H))
                .px(px(6.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .border_b_1()
                .border_color(theme::color(BORDER))
                .overflow_x_scroll()
                .children(items)
                .into_any_element(),
        )
    }
}

/// Uma aba da barra: ícone e nome; a focada com fundo e texto cheio.
fn pane_item(
    pane: &Tab,
    i: usize,
    tab: &Tab,
    key: &TabKey,
    cx: &mut Context<Root>,
) -> Option<AnyElement> {
    let block = pane.block.clone()?;
    let focused = pane.block == tab.block;
    let key = key.clone();
    Some(
        div()
            .id(ElementId::Name(
                format!("pane-tab:{}:{i}", tab.window).into(),
            ))
            .flex_shrink_1()
            .min_w_0()
            .max_w(px(ITEM_MAX))
            .h(px(ITEM_H))
            .px(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(7.0))
            .rounded(px(6.0))
            .text_size(px(13.0))
            .when(focused, |d| d.bg(theme::color(SELECTED)))
            .when(!focused, |d| d.text_color(theme::color(TEXT_DIM)))
            .hover(|st| st.bg(theme::color(HOVER)))
            .on_press(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.focus_pane(&key, block.clone(), cx);
            }))
            .child(sized_badge(&pane.detection, false, ICON))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(display_name(pane).to_owned()),
            )
            .into_any_element(),
    )
}
