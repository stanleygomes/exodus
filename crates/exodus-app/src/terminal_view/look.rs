//! O visual do config no terminal: fonte, tema e formato do cursor. A
//! casca chama [`TerminalView::set_look`] em cada terminal aberto; um
//! terminal novo pega o visual em uso do global `ActiveLook`.

use gpui::Context;

use super::TerminalView;
use super::font::TermFont;
use crate::connection::Applied;
use crate::settings::live::ActiveLook;
use crate::settings::look::{Look, adopt_theme, keep_client_theme};

impl TerminalView {
    /// Troca fonte, tema e cursor na hora (redesenha; a grade nova pede
    /// `terminal.resize` como num resize da janela).
    pub fn set_look(&mut self, look: &Look, font: TermFont, cx: &mut Context<Self>) {
        if font != self.font {
            self.font = font;
            self.cell = None;
        }
        self.take_look(look);
        self.set_blink(look.blink, cx);
        cx.notify();
    }

    /// Fonte em uso.
    #[must_use]
    pub const fn font(&self) -> &TermFont {
        &self.font
    }

    /// Tema do config aplicado no motor (testes e a casca).
    #[must_use]
    pub const fn theme(&self) -> Option<&exodus_term::Theme> {
        self.theme.as_ref()
    }

    pub(super) fn adopt_active_look(&mut self, cx: &Context<Self>) {
        if let Some(active) = cx.try_global::<ActiveLook>() {
            let look = active.0.clone();
            self.take_look(&look);
            self.blink.enabled = look.blink;
        }
    }

    fn take_look(&mut self, look: &Look) {
        self.cache
            .set_default_shape(look.cursor_shape(exodus_term::CursorShape::Block));
        match adopt_theme(&mut self.term, &mut self.theme, look) {
            Ok(true) => self.cache.invalidate(),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "tema não aplicado"),
        }
    }

    /// O stream trouxe tema ou snapshot (ou o config mudou): o tema do
    /// config vale por cima.
    pub(super) fn reapply_theme(&mut self, applied: Applied) {
        match keep_client_theme(&mut self.term, applied, self.theme.as_ref()) {
            Ok(true) => self.cache.invalidate(),
            Ok(false) => {}
            Err(e) => tracing::warn!(error = %e, "tema não aplicado"),
        }
    }
}
