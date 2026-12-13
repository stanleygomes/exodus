//! As linhas do diff da aba de editor: números, sinal, fundo do tipo e o
//! texto com realce de sintaxe, deslocado pela rolagem lateral.

use std::ops::Range;

use exodus_core::git::LineKind;
use gpui::{
    AnyElement, Context, FontStyle, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, SharedString, Styled, StyledText,
    div, px,
};

use super::diff_pane::ROW_H;
use super::style;
use super::tab::EditorTab;
use crate::app::theme::TEXT_DIM;
use crate::git_panel::diff_model::Row;
use crate::settings::themes::to_u32;
use crate::text_edit::highlight::{Span, SpanStyle};
use crate::text_edit::rgba_color;

/// Largura de um número de linha.
const NUMBER_W: f32 = 42.0;

fn highlight(s: &SpanStyle) -> HighlightStyle {
    HighlightStyle {
        color: s.color.map(rgba_color),
        font_weight: s.bold.then_some(FontWeight::BOLD),
        font_style: s.italic.then_some(FontStyle::Italic),
        background_color: s.background.map(rgba_color),
        ..HighlightStyle::default()
    }
}

/// `text` com tabs em 4 espaços e os trechos levados junto (cortados ao
/// tamanho da linha).
fn styled(text: &str, spans: &[Span]) -> StyledText {
    let map = |at: usize| at + text[..at].matches('\t').count() * 3;
    let len = text.len();
    let runs: Vec<(Range<usize>, HighlightStyle)> = spans
        .iter()
        .filter(|s| s.range.start < len && text.is_char_boundary(s.range.start))
        .map(|s| {
            let end = s.range.end.min(len);
            (map(s.range.start)..map(end), highlight(&s.style))
        })
        .filter(|(r, _)| !r.is_empty())
        .collect();
    StyledText::new(text.replace('\t', "    ")).with_highlights(runs)
}

impl EditorTab {
    pub(super) fn diff_row(&self, i: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(d) = &self.diff else {
            return div().into_any_element();
        };
        let row = div()
            .id(("editor-diff-row", i))
            .h(px(ROW_H))
            .w_full()
            .flex()
            .overflow_hidden();
        match d.doc.rows.get(i) {
            Some(Row::Header { text, .. }) => row
                .px(px(8.0))
                .items_center()
                .bg(rgba_color(theme_dim(cx, 0x10)))
                .text_color(crate::app::theme::color(TEXT_DIM))
                .child(SharedString::from(text.clone()))
                .into_any_element(),
            Some(Row::Line { hunk, line }) => self
                .pickable(row, i, None, cx)
                .children(self.cell(*hunk, Some(*line), None, cx))
                .into_any_element(),
            Some(Row::Pair { hunk, left, right }) => {
                let half = |side: bool| {
                    div()
                        .id(("editor-diff-half", i * 2 + usize::from(side)))
                        .w_1_2()
                        .flex()
                        .overflow_hidden()
                };
                let l = self
                    .pickable(half(false), i, Some(false), cx)
                    .children(self.cell(*hunk, *left, Some(false), cx));
                let r = self
                    .pickable(half(true), i, Some(true), cx)
                    .children(self.cell(*hunk, *right, Some(true), cx));
                row.child(l).child(r).into_any_element()
            }
            None => row.into_any_element(),
        }
    }

    fn pickable(
        &self,
        el: gpui::Stateful<gpui::Div>,
        row: usize,
        side: Option<bool>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        if self
            .diff
            .as_ref()
            .is_none_or(|d| d.doc.source.actions().is_empty())
        {
            return el;
        }
        el.cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |t, e: &MouseDownEvent, _, cx| {
                    if let Some(d) = &mut t.diff {
                        d.doc.click(row, side, e.modifiers.control);
                        d.dragging = true;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |t, e: &MouseMoveEvent, _, cx| {
                if let Some(d) = &mut t.diff
                    && d.dragging
                    && e.pressed_button == Some(MouseButton::Left)
                {
                    d.doc.drag_to(row);
                    cx.notify();
                }
            }))
    }

    /// Números, sinal e texto realçado de uma linha (`side` = lado a lado).
    fn cell(
        &self,
        hunk: usize,
        line: Option<usize>,
        side: Option<bool>,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(d) = &self.diff else {
            return Vec::new();
        };
        let Some((li, l)) = line.and_then(|li| Some((li, d.doc.line(hunk, li)?))) else {
            return Vec::new();
        };
        let spans = match l.kind {
            LineKind::Removed => l.old_no.and_then(|n| d.old_spans.get(n as usize - 1)),
            _ => l.new_no.and_then(|n| d.new_spans.get(n as usize - 1)),
        };
        let theme = style::active_theme(cx);
        let ansi = |i: u8, a: u8| (theme.color(i).map_or(0, to_u32) << 8) | u32::from(a);
        let picked = d.doc.selected.contains(&(hunk, li));
        let (sign, bg) = match l.kind {
            LineKind::Added => ("+", Some(ansi(2, 0x26))),
            LineKind::Removed => ("-", Some(ansi(1, 0x26))),
            LineKind::Context => (" ", None),
        };
        let bg = if picked { Some(ansi(4, 0x40)) } else { bg };
        let numbers: Vec<Option<u32>> = match side {
            None => vec![l.old_no, l.new_no],
            Some(false) => vec![l.old_no],
            Some(true) => vec![l.new_no],
        };
        let text = div().flex_1().min_w_0().overflow_hidden().child(
            div()
                .ml(px(-d.scroll_x))
                .whitespace_nowrap()
                .child(styled(&l.text, spans.map_or(&[], Vec::as_slice))),
        );
        let mut out: Vec<AnyElement> = numbers.into_iter().map(number).collect();
        out.push(
            div()
                .w(px(14.0))
                .flex_none()
                .text_color(crate::app::theme::color(TEXT_DIM))
                .child(sign)
                .into_any_element(),
        );
        out.push(text.into_any_element());
        if let Some(bg) = bg {
            return vec![
                div()
                    .size_full()
                    .flex()
                    .bg(rgba_color(bg))
                    .children(out)
                    .into_any_element(),
            ];
        }
        out
    }
}

fn theme_dim(cx: &gpui::App, alpha: u8) -> u32 {
    (to_u32(style::active_theme(cx).foreground) << 8) | u32::from(alpha)
}

fn number(n: Option<u32>) -> AnyElement {
    div()
        .flex_none()
        .w(px(NUMBER_W))
        .pr(px(6.0))
        .flex()
        .justify_end()
        .text_color(crate::app::theme::color(TEXT_DIM))
        .child(SharedString::from(
            n.map(|n| n.to_string()).unwrap_or_default(),
        ))
        .into_any_element()
}
