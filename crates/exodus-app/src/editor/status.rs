//! A barra de status embaixo do editor (dono, 2026-12-28), como a do
//! Xcode e do VS Code: linha e coluna, cursores, linguagem, recuo e fim de
//! linha, e o aviso de só leitura. Texto pequeno e apagado.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, px};

use super::lang::Lang;
use super::tab::EditorTab;
use crate::app::theme::color as ui_color;
use crate::app::theme::{BORDER, TEXT_DIM};
use crate::text_edit::buffer::Buffer;

/// Quantas linhas olhar para adivinhar o recuo.
const SAMPLE: usize = 400;

/// Como o arquivo recua.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indent {
    /// Tab.
    Tabs,
    /// N espaços.
    Spaces(usize),
}

/// O recuo mais comum das primeiras linhas recuadas: tab, ou o menor
/// degrau de espaços entre uma linha e a seguinte (2, 4, 8). Sem nenhuma
/// linha recuada, `None`.
#[must_use]
pub fn detect_indent<'a>(lines: impl IntoIterator<Item = &'a str>) -> Option<Indent> {
    let (mut tabs, mut spaced) = (0usize, 0usize);
    let mut steps = [0usize; 9];
    let mut prev = 0usize;
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        if line.starts_with('\t') {
            tabs += 1;
            continue;
        }
        let n = line.len() - line.trim_start_matches(' ').len();
        if n > 0 {
            spaced += 1;
        }
        let step = n.abs_diff(prev);
        if (1..steps.len()).contains(&step) {
            steps[step] += 1;
        }
        prev = n;
    }
    if tabs == 0 && spaced == 0 {
        return None;
    }
    if tabs > spaced {
        return Some(Indent::Tabs);
    }
    let best = [2, 4, 8, 3]
        .into_iter()
        .max_by_key(|s| steps[*s])
        .filter(|s| steps[*s] > 0)
        .unwrap_or(4);
    Some(Indent::Spaces(best))
}

impl EditorTab {
    /// As partes da barra, da esquerda para a direita.
    fn status_parts(&self, cx: &gpui::App) -> (Vec<String>, Vec<String>) {
        let mut left = Vec::new();
        let mut right = Vec::new();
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

fn indent_of(b: &Buffer) -> Option<Indent> {
    let lines: Vec<String> = (0..b.line_count().min(SAMPLE)).map(|i| b.line(i)).collect();
    detect_indent(lines.iter().map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adivinha_o_recuo() {
        let rust = "fn a() {\n    if x {\n        y();\n    }\n}\n";
        assert_eq!(detect_indent(rust.lines()), Some(Indent::Spaces(4)));
        let yaml = "a:\n  b:\n    c: 1\n  d: 2\n";
        assert_eq!(detect_indent(yaml.lines()), Some(Indent::Spaces(2)));
        let go = "func a() {\n\tif x {\n\t\ty()\n\t}\n}\n";
        assert_eq!(detect_indent(go.lines()), Some(Indent::Tabs));
        assert_eq!(detect_indent("a\nb\n".lines()), None);
    }
}
