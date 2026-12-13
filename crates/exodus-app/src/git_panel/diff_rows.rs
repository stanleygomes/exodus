//! Uma célula de linha do diff: números, sinal, texto com as palavras
//! alteradas realçadas e o fundo do tipo (adicionada, removida,
//! escolhida). Tab vira 4 espaços (com o realce acompanhando).

use std::ops::Range;

use exodus_core::git::LineKind;
use gpui::{
    AnyElement, HighlightStyle, IntoElement, ParentElement, SharedString, Styled, StyledText, div,
    prelude::FluentBuilder, px,
};

use super::diff_model::DiffDoc;
use super::ui::{self, c};
use crate::app::theme::{TEXT, TEXT_DIM};

/// Largura da coluna de um número de linha.
const NUMBER_W: f32 = 38.0;

/// O que desenhar numa célula.
pub(super) struct LineCell {
    old_no: Option<u32>,
    new_no: Option<u32>,
    /// Mostra as duas colunas de número (unificado).
    two_numbers: bool,
    kind: Option<LineKind>,
    text: String,
    emphasis: Option<Range<usize>>,
    picked: bool,
}

/// `text` com tabs expandidos e a faixa `range` levada junto.
#[must_use]
pub(super) fn expand_tabs(
    text: &str,
    range: Option<Range<usize>>,
) -> (String, Option<Range<usize>>) {
    if !text.contains('\t') {
        return (text.to_owned(), range);
    }
    let map = |at: usize| at + text[..at].matches('\t').count() * 3;
    (
        text.replace('\t', "    "),
        range.map(|r| map(r.start)..map(r.end)),
    )
}

impl LineCell {
    /// Célula vazia (lado sem linha no lado a lado).
    pub(super) const fn blank() -> Self {
        Self {
            old_no: None,
            new_no: None,
            two_numbers: false,
            kind: None,
            text: String::new(),
            emphasis: None,
            picked: false,
        }
    }

    fn from_doc(doc: &DiffDoc, hunk: usize, line: usize) -> Self {
        let Some(l) = doc.line(hunk, line) else {
            return Self::blank();
        };
        Self {
            old_no: l.old_no,
            new_no: l.new_no,
            two_numbers: true,
            kind: Some(l.kind),
            text: l.text.clone(),
            emphasis: doc.emphasis.get(&(hunk, line)).cloned(),
            picked: doc.selected.contains(&(hunk, line)),
        }
    }

    /// Linha do unificado.
    pub(super) fn unified(doc: &DiffDoc, hunk: usize, line: usize) -> Self {
        Self::from_doc(doc, hunk, line)
    }

    /// Um lado do lado a lado (`right` = o novo).
    pub(super) fn side(doc: &DiffDoc, hunk: usize, line: usize, right: bool) -> Self {
        let mut cell = Self::from_doc(doc, hunk, line);
        cell.two_numbers = false;
        if right {
            cell.old_no = None;
        } else {
            cell.new_no = None;
        }
        cell
    }

    fn background(&self) -> Option<u32> {
        if self.picked {
            return Some(ui::PICKED_BG);
        }
        match self.kind? {
            LineKind::Added => Some(ui::ADDED_BG),
            LineKind::Removed => Some(ui::REMOVED_BG),
            LineKind::Context => None,
        }
    }

    fn number(n: Option<u32>) -> AnyElement {
        div()
            .flex_none()
            .w(px(NUMBER_W))
            .pr(px(6.0))
            .flex()
            .justify_end()
            .text_color(c(TEXT_DIM))
            .child(SharedString::from(
                n.map(|n| n.to_string()).unwrap_or_default(),
            ))
            .into_any_element()
    }

    /// O elemento.
    pub(super) fn render(self) -> AnyElement {
        let (sign, word_bg) = match self.kind {
            Some(LineKind::Added) => ("+", ui::ADDED_WORD),
            Some(LineKind::Removed) => ("-", ui::REMOVED_WORD),
            _ => (" ", 0),
        };
        let (text, emphasis) = expand_tabs(&self.text, self.emphasis.clone());
        let highlights = emphasis.filter(|r| !r.is_empty()).map(|r| {
            let style = HighlightStyle {
                background_color: Some(c(word_bg)),
                ..HighlightStyle::default()
            };
            (r, style)
        });
        let styled = StyledText::new(text).with_highlights(highlights);
        let numbers = if self.two_numbers {
            vec![Self::number(self.old_no), Self::number(self.new_no)]
        } else {
            vec![Self::number(self.old_no.or(self.new_no))]
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .text_size(px(12.0))
            .when_some(self.background(), |d, bg| d.bg(c(bg)))
            .children(numbers)
            .child(
                div()
                    .flex_none()
                    .w(px(12.0))
                    .text_color(c(TEXT_DIM))
                    .child(sign),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(c(TEXT))
                    .child(styled),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_expande_e_leva_o_realce() {
        assert_eq!(expand_tabs("ab", Some(0..1)), ("ab".to_owned(), Some(0..1)));
        let (t, r) = expand_tabs("\tx = 1", Some(1..2));
        assert_eq!(t, "    x = 1");
        assert_eq!(&t[r.unwrap()], "x");
    }
}
