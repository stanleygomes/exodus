//! O rosto do Moses, o mesmo do Sinai: as tábuas da lei com um
//! rosto, em branco sobre a cor de destaque do tema.

use gpui::{Div, ParentElement as _, Styled as _, div, px, svg};

use crate::app::theme::{self, ACCENT};

/// Na linha da lateral.
pub const SMALL: f32 = 22.0;
/// No alto do painel.
pub const MEDIUM: f32 = 72.0;
/// No estado vazio.
pub const LARGE: f32 = 128.0;

/// Quanto do círculo o desenho ocupa.
const FILL: f32 = 0.74;
const FACE: &[u8] = include_bytes!("../../assets/moses.svg");

/// O avatar.
#[must_use]
pub fn avatar(size: f32) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .bg(theme::color(ACCENT))
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .data(FACE)
                .size(px(size * FILL))
                .text_color(gpui::white()),
        )
}
