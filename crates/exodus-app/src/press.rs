//! Regra única do cursor (DESIGN.md "Cursor"): tudo que age com um
//! clique mostra a mãozinha. [`Press::on_press`] junta o `on_click` com o
//! `cursor_pointer`, e o teste de estrutura (`tests/pointer.rs`) reprova
//! `.on_click(` solto no código. Campo de texto usa o IBeam e borda de
//! arrastar o de redimensionar, cada um no próprio elemento.

use gpui::{App, ClickEvent, StatefulInteractiveElement, Styled, Window};

/// Clique de ação com o cursor de mãozinha.
pub trait Press: StatefulInteractiveElement + Styled {
    /// `on_click` + `cursor_pointer`: o único jeito de pôr clique de ação.
    #[must_use]
    fn on_press(self, listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.cursor_pointer().on_click(listener)
    }
}

impl<E: StatefulInteractiveElement + Styled> Press for E {}
