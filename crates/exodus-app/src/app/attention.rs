//! "Precisa de atenção" na lateral (DESIGN.md): a bolinha nos cabeçalhos
//! de host e sessão (mesmo recolhidos) e o "N precisam de você" no topo,
//! que leva à primeira aba em `blocked`.

use crate::press::Press;
use gpui::{Context, Div, InteractiveElement, ParentElement, Stateful, Styled, div, px};

use super::Root;
use super::rows::ORANGE;
use super::theme::{self, ACCENT, PILL_RADIUS};
use crate::workspace::{Host, Session};

/// Diâmetro da bolinha de atenção.
const DOT: f32 = 7.0;

/// A bolinha na cor de destaque do tema, colada no nome do host ou da
/// sessão (dono, 2026-12-16: o número solto no meio da linha parecia
/// perdido); `None` sem nada pedindo atenção.
fn badge(count: usize) -> Option<Div> {
    (count > 0).then(|| {
        div()
            .flex_none()
            .size(px(DOT))
            .rounded_full()
            .bg(theme::color(ACCENT))
    })
}

/// O nome (cortado com `…` se não couber) e, logo depois, a bolinha.
pub(super) fn named(name: Div, dot: Option<Div>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(name.min_w_0().truncate())
        .children(dot)
}

impl Root {
    /// Bolinha do cabeçalho do host.
    pub(super) fn host_attention(&self, host: &Host) -> Option<Div> {
        badge(self.ws.attention_on_host(&host.id))
    }

    /// Bolinha do cabeçalho da sessão.
    pub(super) fn session_attention(&self, host: &Host, s: &Session) -> Option<Div> {
        badge(self.ws.attention_in_session(&host.id, &s.id))
    }

    /// "N precisam de você" (clique: a primeira); `None` sem ninguém.
    pub(super) fn waiting_banner(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let waiting = self.ws.waiting(&self.prefs);
        let first = waiting.first()?.clone();
        let hint = self
            .keymap
            .keys_for(exodus_core::keymap::Action::AgentNextWaiting)
            .first()
            .map(crate::settings::shortcuts::pretty)
            .unwrap_or_default();
        let text = tp!("agent.need_you", waiting.len());
        Some(
            div()
                .id("waiting")
                .mx(px(8.0))
                .mb(px(6.0))
                .h(px(28.0))
                .px(px(10.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .rounded(px(PILL_RADIUS))
                .bg(theme::with_alpha(ORANGE >> 8, 0.16))
                .text_color(theme::color(ORANGE))
                .text_size(px(12.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .hover(|s| s.bg(theme::with_alpha(ORANGE >> 8, 0.26)))
                .on_press(cx.listener(move |this, _, window, cx| {
                    this.activate(&first, window, cx);
                }))
                .child(div().size(px(7.0)).rounded_full().bg(theme::color(ORANGE)))
                .child(div().flex_1().child(text))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(gpui::FontWeight::NORMAL)
                        .text_color(theme::color(theme::TEXT_DIM))
                        .child(hint),
                ),
        )
    }
}
