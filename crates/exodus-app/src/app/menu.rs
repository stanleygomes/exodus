//! Flutuantes com "vidro desenhado" (DESIGN.md "Vidro": camada tingida a
//! 90%, brilho de 1 px no topo, borda interna clara, sombra curta).

use gpui::{BoxShadow, Div, ParentElement, Styled, div, hsla, point, px};

use super::theme::{self, FLOAT_BORDER, FLOAT_OPACITY, FLOAT_SHINE, FLOAT_TINT};

/// Painel flutuante de vidro desenhado (sem desfoque real: o GPUI não
/// desfoca o próprio conteúdo).
pub(super) fn float_panel() -> Div {
    div()
        .relative()
        .rounded(px(10.0))
        .bg(theme::with_alpha(FLOAT_TINT, FLOAT_OPACITY))
        .border_1()
        .border_color(theme::color(FLOAT_BORDER))
        .shadow(vec![BoxShadow {
            color: hsla(0.0, 0.0, 0.0, theme::FLOAT_SHADOW_ALPHA),
            offset: point(px(0.0), px(6.0)),
            blur_radius: px(theme::FLOAT_SHADOW_BLUR),
            spread_radius: px(0.0),
            inset: false,
        }])
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(10.0))
                .right(px(10.0))
                .h(px(1.0))
                .bg(theme::color(FLOAT_SHINE)),
        )
}
