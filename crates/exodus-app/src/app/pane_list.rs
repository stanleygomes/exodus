//! Os painéis de uma aba com splits, aninhados na lateral logo abaixo da
//! linha da aba (dono, 2026-12-14; ref: Orca), no lugar do antigo menu
//! flutuante. O `›`/`⌄` da linha (ou o clique no ícone empilhado) abre e
//! fecha; aberta, a lista fica à vista até fechar de novo (clicar fora
//! não fecha). Escolher um painel ativa a aba, se preciso, e manda
//! `session.focus_block` ao Rex; a view nova troca o bloco da aba e a
//! casca passa a mostrar aquele terminal.

use crate::press::Press;
use exodus_proto::{BlockId, WindowId};
use gpui::{
    AnyElement, AppContext, Context, Div, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, Styled, div, prelude::FluentBuilder, px,
};

use super::badge::sized_badge;
use super::chrome::{icon, small_svg_button};
use super::theme::{self, HOVER, ROW_RADIUS, ROW_SELECTED, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::Tab;
use crate::workspace::net::focus_block;
use crate::workspace::order::display_name;

/// Recuo das linhas dos painéis (alinha com o nome da aba).
const INDENT: f32 = 40.0;
/// Altura da linha do painel.
const ROW_H: f32 = 30.0;
/// Altura do ícone do painel.
const ICON: f32 = 14.0;

impl Root {
    /// Abre ou fecha a lista dos painéis da aba `key`.
    fn toggle_panes(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if !self.panes_open.remove(key) {
            self.panes_open.insert(key.clone());
        }
        self.model_changed(cx);
    }

    /// Foca o painel `block` da aba `key` (`session.focus_block`); a view
    /// nova troca o terminal mostrado.
    pub(super) fn focus_pane(&self, key: &TabKey, block: BlockId, cx: &mut Context<Self>) {
        let focused = self.ws.tab(key).and_then(|t| t.block.clone());
        if focused.as_ref() == Some(&block) {
            return;
        }
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = focus_block(&control, &key.session, &block);
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "focar o painel falhou");
            }
        })
        .detach();
    }

    /// As linhas dos painéis da aba, se a lista estiver aberta.
    pub(super) fn pane_list(&self, tab: &Tab, key: &TabKey, cx: &mut Context<Self>) -> Option<Div> {
        if tab.panes.is_empty() || !self.panes_open.contains(key) {
            return None;
        }
        let active = self.active.as_ref() == Some(key);
        let rows: Vec<AnyElement> = tab
            .layout_panes()
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let focused = active && p.block == tab.block;
                pane_row(p, i, focused, key, cx)
            })
            .collect();
        Some(div().flex().flex_col().gap(px(1.0)).children(rows))
    }

    /// Na linha da aba com splits: o ícone empilhado clicável e o
    /// `›`/`⌄` (visível no hover e sempre com a lista aberta), os dois
    /// abrem e fecham a lista.
    pub(super) fn pane_controls(
        &self,
        row: Stateful<Div>,
        window: &WindowId,
        key: &TabKey,
        group: &SharedString,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.panes_open.contains(key);
        let (k1, k2) = (key.clone(), key.clone());
        let hit = div()
            .id(SharedString::from(format!("tab-panes:{window}")))
            .absolute()
            .left(px(6.0))
            .top_0()
            .bottom_0()
            .w(px(super::badge::width_of(22.0) + 4.0))
            .cursor_pointer()
            .on_press(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_panes(&k1, cx);
            }));
        let chevron = if open {
            icon::CHEVRON_DOWN
        } else {
            icon::CHEVRON_RIGHT
        };
        let fold = small_svg_button(format!("tab-panes-fold:{window}"), chevron)
            .when(!open, |d| {
                d.invisible().group_hover(group.clone(), |st| st.visible())
            })
            .on_press(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_panes(&k2, cx);
            }));
        row.relative().child(hit).child(fold)
    }
}

/// Uma linha de painel: ícone e nome; o focado da aba ativa com fundo.
fn pane_row(
    pane: &Tab,
    i: usize,
    focused: bool,
    key: &TabKey,
    cx: &mut Context<Root>,
) -> Option<AnyElement> {
    let block = pane.block.clone()?;
    let key = key.clone();
    Some(
        div()
            .id(SharedString::from(format!("pane-row:{}:{i}", key.window)))
            .h(px(ROW_H))
            .pl(px(INDENT))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(ROW_RADIUS))
            .text_size(px(13.0))
            .when(focused, |d| {
                d.bg(theme::color(ROW_SELECTED)).shadow(theme::row_shadow())
            })
            .when(!focused, |d| {
                d.text_color(theme::color(TEXT_DIM))
                    .hover(|s| s.bg(theme::color(HOVER)))
            })
            .on_press(cx.listener(move |this, _, window, cx| {
                if this.active.as_ref() != Some(&key) {
                    this.activate(&key, window, cx);
                }
                this.focus_pane(&key, block.clone(), cx);
            }))
            .child(sized_badge(&pane.detection, false, ICON))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(display_name(pane).to_owned()),
            )
            .into_any_element(),
    )
}
