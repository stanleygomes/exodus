//! O campo de busca no topo da lateral (DESIGN.md "Topo da lateral"), no
//! estilo da busca global (pílula com lupa, como o macOS):
//! t!("sidebar.search") e o atalho discreto à direita. Não guarda texto: clicar abre a busca global (o modal), que
//! é onde se digita; por isso o cursor é a mãozinha, não o I.

use crate::press::Press;
use gpui::{Context, Div, InteractiveElement, ParentElement, Stateful, Styled, div, px};

use super::Root;
use super::chrome::search_pill;
use super::theme::{self, HOVER};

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
        search_pill(HEIGHT)
            .id("sidebar-search")
            .mx(px(8.0))
            // Respiro dos botões do topo (dono, 2026-12-16: estava grudado).
            .mt(px(6.0))
            .mb(px(8.0))
            .hover(|s| s.bg(theme::color(HOVER)))
            // Parece campo, mas é um botão que abre o modal (dono,
            // 2026-12-14): mãozinha, não o I.
            .on_press(cx.listener(|this, _, window, cx| {
                if this.search.is_none() {
                    this.toggle_search(window, cx);
                }
            }))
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
