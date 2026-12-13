//! "Precisa de atenção" na lateral (DESIGN.md): o contador nos cabeçalhos
//! de host e sessão (mesmo recolhidos) e o "N precisam de você" no topo,
//! que leva à primeira aba em `blocked`.

use gpui::{
    Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement, Styled,
    div, px,
};

use super::Root;
use super::rows::{GREEN, ORANGE, RED, pill};
use super::theme::{self, PILL_RADIUS};
use crate::workspace::{AgentState, Host, Session, Tab};

/// Cor do contador: laranja se alguém espera, vermelho se deu erro,
/// verde se só terminou.
fn tone<'a>(tabs: impl Iterator<Item = &'a Tab>) -> u32 {
    let mut color = GREEN;
    for t in tabs {
        match t.agent {
            Some(AgentState::Blocked) => return ORANGE,
            Some(AgentState::Error) => color = RED,
            _ => {}
        }
    }
    color
}

/// Contador de atenção do cabeçalho; `None` sem nada.
fn badge(count: usize, color: u32) -> Option<Div> {
    (count > 0).then(|| pill(count.to_string(), color))
}

impl Root {
    /// Contador do cabeçalho do host.
    pub(super) fn host_attention(&self, host: &Host) -> Option<Div> {
        let tabs = host.sessions.iter().flat_map(|s| s.tabs.iter());
        badge(self.ws.attention_on_host(&host.id), tone(tabs))
    }

    /// Contador do cabeçalho da sessão.
    pub(super) fn session_attention(&self, host: &Host, s: &Session) -> Option<Div> {
        badge(
            self.ws.attention_in_session(&host.id, &s.id),
            tone(s.tabs.iter()),
        )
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
        let text = match waiting.len() {
            1 => "1 precisa de você".to_owned(),
            n => format!("{n} precisam de você"),
        };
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
                .on_click(cx.listener(move |this, _, window, cx| {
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
