//! O campo da busca global e os títulos dos grupos de resultados.

use gpui::{IntoElement, ParentElement, Styled, div, px};

use super::theme::{self, TEXT_DIM};

/// O cursor do campo.
const CARET: &str = "▏"; // no-i18n: glifo

/// O campo: lupa e o texto digitado (ou a dica).
pub(super) fn query_row(query: &str) -> gpui::Div {
    // O cursor aparece já vazio: sem ele o campo não parecia focado.
    let text = if query.is_empty() {
        div().flex().child(CARET).child(
            div()
                .text_color(theme::color(TEXT_DIM))
                .child(t!("search.placeholder")),
        )
    } else {
        div().child(format!("{query}{CARET}"))
    };
    div()
        .h(px(46.0))
        .px(px(14.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .text_size(px(15.0))
        .child(
            gpui::svg()
                .data(super::chrome::icon::SEARCH)
                .flex_none()
                .size(px(16.0))
                .text_color(theme::color(TEXT_DIM)),
        )
        .child(text)
}

/// Título de um grupo de resultados.
pub(super) fn group_title(text: &'static str) -> gpui::AnyElement {
    div()
        .px(px(14.0))
        .pt(px(8.0))
        .pb(px(4.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme::color(TEXT_DIM))
        .child(text)
        .into_any_element()
}
