//! Formatar o documento (dono, 2026-12-19: o "formatar" das dev tools do
//! Solomon, dentro do editor). A linguagem sai da extensão do arquivo e o
//! formatador do core (`exodus_core::format`): JSON nosso (não mexe em
//! número nem na ordem das chaves), YAML, CSS/SCSS/Less, HTML e XML pelos
//! formatadores do dprint. Vira uma edição só: Ctrl+Z desfaz. Erro vai
//! para o aviso da aba com linha e coluna.

use exodus_core::format::{self, Lang};
use gpui::{Context, Window};

use super::tab::{EditorTab, Notice};
use crate::i18n::core_text;

impl EditorTab {
    /// A linguagem com formatador do arquivo, pela extensão.
    pub(super) fn format_lang(&self) -> Option<Lang> {
        Lang::of_extension(self.path.extension()?.to_str()?)
    }

    /// Se o botão "Formatar" aparece.
    pub(super) fn can_format(&self) -> bool {
        self.format_lang().is_some()
    }

    /// Formata (ou, `minify` em JSON, compacta) o texto todo.
    pub(super) fn format_doc(&mut self, minify: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(lang) = self.format_lang() else {
            self.notice = Some(Notice::Info(t!("editor.format.unsupported").into()));
            return cx.notify();
        };
        let Some(ed) = self.editor().cloned() else {
            return;
        };
        if self.read_only.is_some() {
            return;
        }
        let text = ed.read(cx).text();
        let done = if minify && lang.minifies() {
            format::minify(lang, &text)
        } else {
            format::pretty(lang, &text)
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
