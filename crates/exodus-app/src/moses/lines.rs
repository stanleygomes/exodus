//! As peças do perfil do Moses: a linha de um arquivo ou rotina, o título
//! de um grupo e a dica apagada.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    div, px,
};

use super::snapshot::RoutineLine;
use crate::app::theme::{self, HOVER, ROW_RADIUS, TEXT_DIM};
use crate::git_panel::history::{from_now, relative};

/// A segunda linha de uma rotina: quando, a próxima vez e a última.
pub(super) fn routine_detail(r: &RoutineLine, now: i64) -> String {
    let mut parts = vec![r.when.clone()];
    if !r.enabled {
        parts.push(t!("moses.off").to_owned());
    } else if let Some(next) = r.next.and_then(|n| i64::try_from(n).ok()) {
        parts.push(t!("moses.next", when = from_now(next, now)));
    }
    if let Some(last) = &r.last {
        let at = i64::try_from(last.started).unwrap_or(now);
        let key = match (last.finished, last.ok()) {
            (None, _) => t!("moses.running", when = relative(at, now)),
            (Some(_), true) => t!("moses.last_ok", when = relative(at, now)),
            (Some(_), false) => t!("moses.last_failed", when = relative(at, now)),
        };
        parts.push(key);
    }
    parts.join(" · ")
}

/// Uma linha: ícone, nome e o detalhe apagado.
pub(super) fn line(
    id: impl Into<gpui::ElementId>,
    glyph: &'static [u8],
    name: impl Into<SharedString>,
    detail: String,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .mx(px(6.0))
        .px(px(10.0))
        .py(px(7.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .rounded(px(ROW_RADIUS))
        .hover(|s| s.bg(theme::color(HOVER)))
        .child(
            gpui::svg()
                .data(glyph)
                .flex_none()
                .size(px(16.0))
                .text_color(theme::color(TEXT_DIM)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .child(div().text_size(px(13.0)).truncate().child(name.into()))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme::color(TEXT_DIM))
                        .truncate()
                        .child(detail),
                ),
        )
}

pub(super) fn heading(text: &'static str) -> AnyElement {
    div()
        .px(px(16.0))
        .pt(px(14.0))
        .pb(px(4.0))
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::color(TEXT_DIM))
        .child(text)
        .into_any_element()
}

pub(super) fn hint(text: impl Into<SharedString>) -> AnyElement {
    div()
        .px(px(16.0))
        .py(px(6.0))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .text_color(theme::color(TEXT_DIM))
        .child(text.into())
        .into_any_element()
}
