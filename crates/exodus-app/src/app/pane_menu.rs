//! O menu dos painéis de uma aba com splits (clique no ícone empilhado
//! ou no `⌄` do hover): o focado e os outros, com ícone e nome. Escolher
//! um manda `session.focus_block` ao Rex; a view nova troca o bloco da
//! aba e a casca passa a mostrar aquele terminal (e os outros clients
//! também veem o foco mudar).

use crate::press::Press;
use exodus_proto::{BlockId, WindowId};
use gpui::{
    AppContext, ClickEvent, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    Point, SharedString, Stateful, Styled, div, prelude::FluentBuilder, px,
};

use super::badge::sized_badge;
use super::chrome::{icon, show_on_hover, small_svg_button};
use super::menu::float_panel;
use super::theme::{self, HOVER, TEXT_DIM};
use super::{Root, TabKey};
use crate::workspace::Tab;
use crate::workspace::net::focus_block;
use crate::workspace::order::display_name;

/// O menu aberto: de qual aba e onde.
pub(super) struct PaneMenu {
    key: TabKey,
    at: Point<Pixels>,
}

impl Root {
    /// Abre (ou fecha, se já aberto para a mesma aba) o menu dos painéis.
    pub(super) fn toggle_pane_menu(
        &mut self,
        key: TabKey,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let same = self.pane_menu.as_ref().is_some_and(|m| m.key == key);
        self.pane_menu = (!same).then_some(PaneMenu { key, at });
        cx.notify();
    }

    fn pick_pane(&mut self, block: BlockId, cx: &mut Context<Self>) {
        let Some(menu) = self.pane_menu.take() else {
            return;
        };
        cx.notify();
        self.focus_pane(&menu.key, block, cx);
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

    /// O menu, se aberto (some sozinho se a aba perdeu os splits).
    pub(super) fn pane_menu_view(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let menu = self.pane_menu.as_ref()?;
        let tab = self.ws.tab(&menu.key).filter(|t| !t.panes.is_empty())?;
        let rows = self.pane_rows(tab, cx);
        let panel = float_panel()
            .w(px(220.0))
            .p(px(6.0))
            .text_size(px(12.5))
            .child(
                div()
                    .px(px(8.0))
                    .py(px(3.0))
                    .text_size(px(11.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(t!("sidebar.panes")),
            )
            .children(rows);
        Some(
            div()
                .id("pane-menu-backdrop")
                .absolute()
                .size_full()
                .on_press(cx.listener(|this, _, _, cx| {
                    this.pane_menu = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .absolute()
                        .left(menu.at.x)
                        .top(menu.at.y + px(14.0))
                        .child(panel),
                ),
        )
    }

    fn pane_rows(&self, tab: &Tab, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        std::iter::once(tab)
            .chain(tab.panes.iter())
            .enumerate()
            .filter_map(|(i, p)| {
                let block = p.block.clone()?;
                let current = i == 0;
                Some(
                    div()
                        .id(("pane", i))
                        .px(px(8.0))
                        .h(px(30.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(6.0))
                        .hover(|s| s.bg(theme::color(HOVER)))
                        .on_press(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pick_pane(block.clone(), cx);
                        }))
                        .child(sized_badge(&p.detection, false, 18.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(display_name(p).to_owned()),
                        )
                        .when(current, |d| {
                            d.child(div().text_color(theme::color(TEXT_DIM)).child("✓"))
                        }),
                )
            })
            .map(IntoElement::into_any_element)
            .collect()
    }

    /// Na linha da aba com splits: o ícone empilhado clicável e o `⌄` do
    /// hover, os dois abrem o menu dos painéis.
    pub(super) fn pane_controls(
        &self,
        row: Stateful<Div>,
        window: &WindowId,
        key: &TabKey,
        group: &SharedString,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (k1, k2) = (key.clone(), key.clone());
        let hit = div()
            .id(SharedString::from(format!("tab-panes:{window}")))
            .absolute()
            .left(px(6.0))
            .top_0()
            .bottom_0()
            .w(px(super::badge::width_of(22.0) + 4.0))
            .cursor_pointer()
            .on_press(cx.listener(move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.toggle_pane_menu(k1.clone(), e.position(), cx);
            }));
        let more = small_svg_button(format!("tab-panes-more:{window}"), icon::CHEVRON_DOWN);
        let more = show_on_hover(more, group.clone()).on_press(cx.listener(
            move |this, e: &ClickEvent, _, cx| {
                cx.stop_propagation();
                this.toggle_pane_menu(k2.clone(), e.position(), cx);
            },
        ));
        row.relative().child(hit).child(more)
    }
}
