//! Prévia de Markdown no editor (dono, 2026-12-28): um botão no cabeçalho
//! (ou Ctrl+Shift+M) troca o texto pela página formatada e volta. O
//! texto é relido só quando muda.

pub mod parse;
mod view;

use std::rc::Rc;

use gpui::{AnyElement, Context, Focusable, SharedString, Window};

use super::lang::Lang;
use super::tab::EditorTab;
use parse::Block;

/// O estado da prévia de uma aba.
#[derive(Default)]
pub struct Preview {
    /// Mostrando a prévia.
    pub on: bool,
    cache: Option<(u64, Rc<Vec<Block>>)>,
}

impl Preview {
    /// A prévia de `text` (versão `version` do texto).
    pub fn render(
        &mut self,
        version: u64,
        text: impl FnOnce() -> String,
        mono: &SharedString,
    ) -> AnyElement {
        let blocks = match &self.cache {
            Some((v, b)) if *v == version => b.clone(),
            _ => {
                let b = Rc::new(parse::parse(&text()));
                self.cache = Some((version, b.clone()));
                b
            }
        };
        view::preview(&blocks, mono)
    }
}

impl EditorTab {
    /// Troca entre o texto e a prévia (só em Markdown). Na prévia o foco
    /// fica na aba, para o atalho voltar.
    pub(super) fn toggle_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.lang != Some(Lang::Markdown) {
            return;
        }
        self.md.on = !self.md.on;
        let focus = self.focus_handle(cx);
        window.focus(&focus, cx);
        cx.notify();
    }
}
