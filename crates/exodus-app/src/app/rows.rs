//! Peças da lateral (DESIGN.md "Linha da aba"): o ícone (quadrado
//! arredondado na cor da marca), a linha `ícone · nome · caminho`, o
//! cabeçalho da sessão e o do host.

use exodus_core::detect::Detection;
use gpui::{
    AnyElement, Div, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, div,
    prelude::FluentBuilder, px, rgb,
};

use super::theme::{self, ACCENT, TEXT, TEXT_DIM};
use crate::workspace::icons::glyph;
use crate::workspace::order::display_name;
use crate::workspace::{AgentState, Tab};

/// O ícone da aba. Ponto de troca: os SVGs do Simple Icons entram aqui.
pub(super) fn badge(d: &Detection, dot: bool) -> AnyElement {
    let g = glyph(d.icon, d.color);
    div()
        .relative()
        .flex_none()
        .size(px(18.0))
        .rounded(px(5.0))
        .bg(rgb(g.bg))
        .border_1()
        .border_color(theme::color(0xffff_ff1a))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(9.0))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(g.fg))
        .child(g.text)
        .when(dot, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(-3.0))
                    .right(px(-3.0))
                    .size(px(7.0))
                    .rounded_full()
                    .bg(theme::color(ACCENT)),
            )
        })
        .into_any_element()
}

/// Selo à direita da linha conforme o estado do agente.
fn state_mark(tab: &Tab) -> Option<Div> {
    let (text, color) = match tab.agent? {
        AgentState::Working => ("•••", TEXT_DIM),
        AgentState::Blocked => ("precisa de você", 0xf59e_0bff),
        AgentState::Done => ("✓", 0x22c5_5eff),
        AgentState::Error => ("erro", 0xef44_44ff),
    };
    Some(
        div()
            .flex_none()
            .text_size(px(10.5))
            .text_color(theme::color(color))
            .child(text),
    )
}

/// Conteúdo da linha da aba (sem interação; quem chama põe clique,
/// arrastar e o fundo de selecionada).
pub(super) fn tab_line(tab: &Tab) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .min_w_0()
        .flex_1()
        .child(badge(&tab.detection, tab.unseen))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .gap(px(5.0))
                .overflow_hidden()
                .child(
                    div()
                        .flex_none()
                        .max_w(px(130.0))
                        .truncate()
                        .child(display_name(tab).to_owned()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(theme::color(TEXT_DIM))
                        .child(tab.detection.path.clone()),
                ),
        )
        .children(state_mark(tab))
}

/// Ícone do host (notebook desenhado).
pub(super) fn host_icon() -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w(px(13.0))
                .h(px(9.0))
                .rounded(px(2.0))
                .border_1()
                .border_color(theme::color(TEXT)),
        )
        .child(
            div()
                .w(px(16.0))
                .h(px(1.5))
                .rounded(px(1.0))
                .bg(theme::color(TEXT)),
        )
}

/// Fantasma do que está sendo arrastado.
pub(super) struct Ghost(pub SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(4.0))
            .rounded(px(6.0))
            .bg(theme::with_alpha(theme::FLOAT_TINT, theme::FLOAT_OPACITY))
            .border_1()
            .border_color(theme::color(theme::FLOAT_BORDER))
            .text_size(px(12.5))
            .text_color(theme::color(TEXT))
            .font_family(theme::UI_FONT)
            .child(self.0.clone())
    }
}
