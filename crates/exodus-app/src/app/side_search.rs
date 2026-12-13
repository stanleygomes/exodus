//! O campo de busca no topo da lateral (DESIGN.md "Topo da lateral"), no
//! estilo do campo de busca do macOS: lupa, t!("sidebar.search") e o atalho discreto
//! à direita. Não guarda texto: clicar abre a busca global (o modal), que
//! é onde se digita.

use gpui::{
    Context, CursorStyle, Div, InteractiveElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px, svg,
};

use super::Root;
use super::chrome::icon::SEARCH;
use super::theme::{self, GROUP_BG, HOVER, TEXT_DIM};

/// Altura do campo.
const HEIGHT: f32 = 28.0;

impl Root {
    /// O campo t!("sidebar.search") (clique: abre a busca global).
    pub(super) fn sidebar_search(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let hint = self
            .keymap
            .keys_for(exodus_core::keymap::Action::SessionSwitch)
            .first()
            .map(crate::settings::shortcuts::pretty)
            .unwrap_or_default();
        div()
            .id("sidebar-search")
            .mx(px(8.0))
            .mb(px(8.0))
            .h(px(HEIGHT))
            .flex_none()
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .rounded(px(7.0))
            .bg(theme::color(GROUP_BG))
            .hover(|s| s.bg(theme::color(HOVER)))
            .text_size(px(13.0))
            .text_color(theme::color(TEXT_DIM))
            .cursor(CursorStyle::IBeam)
            // no-pointer: it is a text field, so it shows the text cursor.
            .on_click(cx.listener(|this, _, window, cx| {
                if this.search.is_none() {
                    this.toggle_search(window, cx);
                }
            }))
            .child(
                svg()
                    .data(SEARCH)
                    .flex_none()
                    .size(px(14.0))
                    .text_color(theme::color(TEXT_DIM)),
            )
            .child(div().flex_1().truncate().child(t!("sidebar.search")))
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .opacity(0.7)
                    .child(hint),
            )
    }
}
