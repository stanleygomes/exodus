//! Janela estreita com vários painéis (multiplexador, fase 4; como o Rex
//! no iPhone): só o painel focado na tela, e embaixo uma cápsula com o
//! ícone de cada painel para trocar. Largo de novo, volta a árvore.

use crate::press::Press;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::badge::sized_badge;
use super::live::PaneKey;
use super::theme::{self, FLOAT_BORDER, FLOAT_OPACITY, FLOAT_TINT, SELECTED};
use super::{Root, SIDEBAR_W, TabKey};
use crate::workspace::Tab;
use crate::workspace::order::display_name;

/// Abaixo desta largura da área dos painéis, só o focado aparece.
const NARROW_W: f32 = 560.0;
/// Ícone da cápsula.
const PILL_ICON: f32 = 18.0;

impl Root {
    /// A área dos painéis está estreita demais para a árvore?
    pub(super) fn follow_narrow(&mut self, window: &Window) {
        let side = if self.sidebar { SIDEBAR_W } else { 0.0 };
        let panel = if self.panel.open {
            self.panel_width(window)
        } else {
            0.0
        };
        let area = f32::from(window.viewport_size().width) - side - panel;
        self.panes.narrow = area < NARROW_W;
    }

    /// Só o painel focado, com a cápsula dos painéis por cima embaixo.
    pub(super) fn narrow_tree(
        &self,
        key: &TabKey,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(focused) = tab.block.clone() else {
            return div().into_any_element();
        };
        let items: Vec<AnyElement> = tab
            .visible_blocks()
            .into_iter()
            .filter_map(|b| {
                let pane = tab.pane(&b)?;
                let on = b == focused;
                let (k, view) = (
                    key.clone(),
                    self.views.get(&PaneKey::new(key, Some(&b))).cloned(),
                );
                let tip = display_name(pane).to_owned();
                Some(
                    div()
                        .id(SharedString::from(format!("pane-pill:{b}")))
                        .p(px(5.0))
                        .rounded_full()
                        .cursor_pointer()
                        .when(on, |d| d.bg(theme::color(SELECTED)))
                        .tooltip(super::history_tip::text(tip))
                        .on_press(cx.listener(move |this, _, window, cx| {
                            if let Some(v) = &view {
                                window.focus(&v.focus_handle(cx), cx);
                            }
                            this.click_pane(&k, &b, cx);
                        }))
                        .child(sized_badge(&pane.detection, false, PILL_ICON))
                        .into_any_element(),
                )
            })
            .collect();
        let pill = div()
            .absolute()
            .bottom(px(14.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(2.0))
                    .p(px(3.0))
                    .rounded_full()
                    .bg(theme::with_alpha(FLOAT_TINT, FLOAT_OPACITY))
                    .border_1()
                    .border_color(theme::color(FLOAT_BORDER))
                    .children(items),
            );
        div()
            .relative()
            .size_full()
            .flex()
            .child(self.pane_card(key, tab, &focused, false, cx))
            .child(pill)
            .into_any_element()
    }
}
