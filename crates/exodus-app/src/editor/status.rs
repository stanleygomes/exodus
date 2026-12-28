//! A barra de status embaixo do editor (dono, 2026-12-28), como a do
//! Xcode e do VS Code: linha e coluna, cursores, linguagem, recuo e fim de
//! linha, e o aviso de só leitura. Texto pequeno e apagado.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, px};

use super::lang::Lang;
use super::tab::EditorTab;
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT_DIM};
use crate::text_edit::indent::{Indent, of_buffer as indent_of};

impl EditorTab {
    /// As partes da barra, da esquerda para a direita.
    fn status_parts(&self, cx: &gpui::App) -> (Vec<String>, Vec<String>) {
        let mut left = Vec::new();
        let mut right = Vec::new();
        if matches!(self.body, super::tab::Body::Image) {
            let size = std::fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
            left.push(crate::files::columns::size_text(size));
            right.push(crate::files::columns::kind_text(&self.path, false));
            return (left, right);
        }
        if let Some(ed) = self.editor() {
            let m = ed.read(cx).model();
            let b = m.buffer();
            let (line, _) = b.point(m.selection().head);
            let col = b
                .slice(b.line_start(line)..m.selection().head)
                .chars()
                .count();
            left.push(t!("editor.cursor_pos", line = line + 1, col = col + 1));
            let n = m.selections().len();
            if n > 1 {
                left.push(tp!("editor.cursors", n));
            }
            if let Some(indent) = indent_of(b) {
                right.push(match indent {
                    Indent::Tabs => t!("editor.status.tabs").to_owned(),
                    Indent::Spaces(n) => t!("editor.status.spaces", n = n),
                });
            }
            right.push(if b.crlf() { "CRLF" } else { "LF" }.to_owned()); // no-i18n: nome técnico
        }
        right.push(
            self.lang
                .map_or(t!("editor.plain_text"), Lang::name)
                .to_owned(),
        );
        if let Some(ro) = &self.read_only {
            left.push(ro.to_string());
        }
        (left, right)
    }

    /// A barra de status.
    pub(super) fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (left, right) = self.status_parts(cx);
        let part = |t: String| div().flex_none().child(SharedString::from(t));
        div()
            .flex_none()
            .h(px(22.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .border_t_1()
            .border_color(ui_color(BORDER))
            .text_size(px(11.5))
            .text_color(ui_color(TEXT_DIM))
            .children(left.into_iter().map(part))
            .child(div().flex_1())
            .children(right.into_iter().map(part))
    }
}
