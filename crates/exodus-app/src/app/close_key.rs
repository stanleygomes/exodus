//! Ctrl+W fecha o painel focado que não é terminal (dono, 2026-12-21):
//! um app (Git, Arquivos, Notas), o cartão de arquivo ou a aba do editor.
//! No terminal, Ctrl+W continua sendo do shell (apagar a palavra); para
//! fechar o painel do terminal segue o Ctrl+Shift+W.

use gpui::{Context, Focusable as _, KeyDownEvent, Window};

use super::Root;
use super::diff_card::Side;

/// É o Ctrl+W puro (sem Shift, Alt nem Super)?
fn is_ctrl_w(e: &KeyDownEvent) -> bool {
    let m = &e.keystroke.modifiers;
    m.control && !m.shift && !m.alt && !m.platform && e.keystroke.key == "w"
}

impl Root {
    /// Trata o Ctrl+W; `true` se fechou algo (a tecla não segue).
    pub(super) fn close_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !is_ctrl_w(e) {
            return false;
        }
        if e.is_held {
            // Segurar não fecha painel após painel.
            return self.focus_off_terminal(window, cx);
        }
        if self.file_card_focused(window, cx) {
            self.close_side(Side::File, window, cx);
            return true;
        }
        if let Some(app) = self.focused_app(window, cx) {
            self.close_app(app, window, cx);
            return true;
        }
        let editor = self.active.clone().filter(|k| {
            k.is_local()
                && self.active_view().is_some_and(|v| {
                    v.terminal().is_none() && v.focus_handle(cx).contains_focused(window, cx)
                })
        });
        match editor {
            Some(key) => {
                self.close_tab(&key, cx);
                true
            }
            None => false,
        }
    }

    /// O foco está fora dos terminais (num app, cartão ou editor)?
    fn focus_off_terminal(&self, window: &Window, cx: &Context<Self>) -> bool {
        !self.views.iter().any(|(_, v)| {
            v.terminal()
                .is_some_and(|t| t.focus_handle(cx).contains_focused(window, cx))
        })
    }

    fn file_card_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.panel
            .file_card
            .as_ref()
            .is_some_and(|c| c.view.focus_handle(cx).contains_focused(window, cx))
    }

    /// O app da aba ativa que tem o teclado.
    fn focused_app(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<crate::workspace::dock::App> {
        let app = self.panel.focused?;
        let open = self
            .active
            .as_ref()
            .and_then(|k| self.dock(k))
            .is_some_and(|d| d.has(app));
        let view = self.panel.view.clone().filter(|_| open)?;
        let handle = view.update(cx, |p, cx| p.focus_of(app, window, cx))?;
        handle.contains_focused(window, cx).then_some(app)
    }
}
