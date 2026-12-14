//! Abas dos painéis (dono, 2026-12-14; ref: Orca): os painéis da aba
//! ativa como abas, na ordem do layout. Com a lateral aberta ficam na
//! barra de título (no lugar do antigo `sessão › nome — título`);
//! recolhida, a barra mostra as abas da sessão e estas descem para o topo
//! do cartão. Clique foca o painel (`session.focus_block`); × no hover e
//! botão do meio fecham (`block.close`; o último painel fecha a aba pelas
//! regras de `close_tab`); `+` e Ctrl+T abrem um painel novo
//! (`session.new_split`). Sem espaço, a fila rola (roda do mouse) e a
//! focada sempre aparece.

use crate::press::Press;
use exodus_proto::BlockId;
use gpui::{
    AnyElement, AppContext, Context, Div, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::badge::sized_badge;
use super::chrome;
use super::theme::{self, BORDER, HOVER, SELECTED, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::net::{close_block, new_split};
use crate::workspace::order::display_name;
use crate::workspace::{Tab, TabKind};

/// Altura da barra no cartão.
const BAR_H: f32 = 34.0;
/// Altura da aba.
const ITEM_H: f32 = 28.0;
/// Altura do ícone.
const ICON: f32 = 14.0;
/// Largura mínima da aba (abaixo disso, a fila rola).
const ITEM_MIN: f32 = 96.0;
/// Largura máxima da aba.
const ITEM_MAX: f32 = 220.0;

/// Rolagem da fila e o último painel trazido à vista.
#[derive(Default)]
pub(super) struct PaneStrip {
    scroll: ScrollHandle,
    shown: Option<BlockId>,
}

impl Root {
    /// Antes de desenhar: se o painel focado mudou, rola até ele.
    pub(super) fn follow_pane_strip(&mut self) {
        let Some(tab) = self.active.as_ref().and_then(|k| self.ws.tab(k)) else {
            return;
        };
        if self.pane_strip.shown == tab.block {
            return;
        }
        let pos = tab.layout_panes().iter().position(|p| p.block == tab.block);
        self.pane_strip.shown.clone_from(&tab.block);
        if let Some(pos) = pos {
            self.pane_strip.scroll.scroll_to_item(pos);
        }
    }

    /// A fila de abas dos painéis e o `+`, para a barra de título.
    pub(super) fn pane_tabs(&self, cx: &mut Context<Self>) -> Div {
        let key = self.active.clone();
        let tab = key.as_ref().and_then(|k| self.ws.tab(k));
        let terminal = tab.is_some_and(|t| matches!(t.kind, TabKind::Terminal));
        let items: Vec<AnyElement> = match (key, tab) {
            (Some(key), Some(tab)) if terminal => tab
                .layout_panes()
                .into_iter()
                .enumerate()
                .filter_map(|(i, p)| pane_item(p, i, tab, &key, cx))
                .collect(),
            _ => Vec::new(),
        };
        let row = div()
            .id("pane-tabs")
            .flex_shrink_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.0))
            .overflow_x_scroll()
            .track_scroll(&self.pane_strip.scroll)
            .children(items);
        // O resto da largura fica vazio: arrasta a janela.
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .child(row)
            .when(terminal, |d| d.child(self.pane_plus(cx)))
    }

    /// As abas dos painéis no topo do cartão (lateral recolhida).
    pub(super) fn pane_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tab = self.active.as_ref().and_then(|k| self.ws.tab(k))?;
        if !matches!(tab.kind, TabKind::Terminal) {
            return None;
        }
        Some(
            div()
                .flex_none()
                .h(px(BAR_H))
                .px(px(6.0))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(theme::color(BORDER))
                .child(self.pane_tabs(cx))
                .into_any_element(),
        )
    }

    fn pane_plus(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        chrome::small_svg_button("pane-new", chrome::icon::PLUS)
            .tooltip(super::history_tip::text(t!("action.pane_new")))
            .on_press(cx.listener(|this, _, _, cx| this.new_pane(cx)))
    }

    /// Painel novo (shell) ao lado do focado da aba ativa, já focado.
    pub(super) fn new_pane(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.active.clone().filter(|k| !k.is_local()) else {
            return;
        };
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = new_split(&control, &key.session, &key.window);
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "painel novo falhou");
            }
        })
        .detach();
    }

    /// Fecha o painel `block` da aba `key`; o último fecha a aba (com as
    /// regras e a confirmação de `close_tab`).
    fn close_pane(&mut self, key: &TabKey, block: BlockId, cx: &mut Context<Self>) {
        let single = self.ws.tab(key).is_none_or(|t| t.panes.is_empty());
        if single {
            return self.close_tab(key, cx);
        }
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = close_block(&control, &key.session, &block);
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "fechar o painel falhou");
            }
        })
        .detach();
    }
}

/// Uma aba: ícone e nome; a focada com fundo e texto cheio; × no hover.
fn pane_item(
    pane: &Tab,
    i: usize,
    tab: &Tab,
    key: &TabKey,
    cx: &mut Context<Root>,
) -> Option<AnyElement> {
    let block = pane.block.clone()?;
    let focused = pane.block == tab.block;
    let group = SharedString::from(format!("pane-tab:{}:{i}", tab.window));
    let (k1, k2, k3) = (key.clone(), key.clone(), key.clone());
    let (b1, b2, b3) = (block.clone(), block.clone(), block);
    let close = chrome::show_on_hover(
        chrome::small_svg_button(
            format!("pane-close:{}:{i}", tab.window),
            chrome::icon::CLOSE,
        ),
        group.clone(),
    )
    .on_press(cx.listener(move |this, _, _, cx| {
        cx.stop_propagation();
        this.close_pane(&k1, b1.clone(), cx);
    }));
    Some(
        div()
            .id(ElementId::Name(group.clone()))
            .group(group)
            .flex_none()
            .min_w(px(ITEM_MIN))
            .max_w(px(ITEM_MAX))
            .h(px(ITEM_H))
            .pl(px(10.0))
            .pr(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(7.0))
            .rounded(px(7.0))
            .text_size(px(13.0))
            .when(focused, |d| d.bg(theme::color(SELECTED)))
            .when(!focused, |d| d.text_color(theme::color(TEXT_DIM)))
            .hover(|st| st.bg(theme::color(HOVER)))
            // Segura o clique: sem isso a barra começa a mover a janela.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.close_pane(&k2, b2.clone(), cx);
                }),
            )
            .on_press(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.focus_pane(&k3, b3.clone(), cx);
            }))
            .child(sized_badge(&pane.detection, false, ICON))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(display_name(pane).to_owned()),
            )
            .child(close)
            .into_any_element(),
    )
}
