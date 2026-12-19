//! Formatar o documento (dono, 2026-12-19: o "formatar" das dev tools do
//! Solomon, dentro do editor): JSON por enquanto, com o formatador do
//! core (`exodus_core::format`), que não mexe em número nem na ordem das
//! chaves. Vira uma edição só: Ctrl+Z desfaz. Erro vai para o aviso da
//! aba com linha e coluna.

use exodus_core::format::{Indent, json};
use gpui::{Context, Window};

use super::lang::Lang;
use super::tab::{EditorTab, Notice};
use crate::i18n::core_text;

impl EditorTab {
    /// Se o botão "Formatar" aparece (a linguagem tem formatador).
    pub(super) fn can_format(&self) -> bool {
        self.lang == Some(Lang::Json)
    }

    /// Formata (ou, `minify`, compacta) o texto todo.
    pub(super) fn format_doc(&mut self, minify: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_format() {
            self.notice = Some(Notice::Info(t!("editor.format.unsupported").into()));
            return cx.notify();
        }
        let Some(ed) = self.editor().cloned() else {
            return;
        };
        if self.read_only.is_some() {
            return;
        }
        let text = ed.read(cx).text();
        let done = if minify {
            json::minify(&text)
        } else {
            json::pretty(&text, Indent::Spaces(2))
        };
        match done {
            Ok(out) => {
                self.notice = None;
                ed.update(cx, |e, cx| e.edit_model(|m| m.set_text(&out), window, cx));
            }
            Err(e) => {
                let why = core_text::format_error(&e);
                self.notice = Some(Notice::Info(why.into()));
            }
        }
        cx.notify();
    }
}
