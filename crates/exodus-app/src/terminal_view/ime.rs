//! Método de entrada (IME, compose do Wayland): o texto confirmado vai
//! como tecla com `text`; o texto em composição é desenhado sublinhado a
//! partir do cursor (`element.rs`) e a caixa de candidatos do IME fica
//! sobre o trecho pedido ([`columns_before`] diz onde, em colunas).

use std::ops::Range;

use gpui::{Bounds, Context, EntityInputHandler, Pixels, UTF16Selection, Window, point, px, size};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use super::TerminalView;
use super::keys;

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.preedit.as_ref().map(|t| 0..t.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.preedit = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.preedit.take().is_some() {
            cx.notify();
        }
        if !text.is_empty() && !self.find_text(text, cx) {
            self.send_key(&keys::text_input(text), cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.preedit = (!text.is_empty()).then(|| text.to_owned());
        self.restart_blink();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // Caixa de candidatos do IME sobre o trecho em composição.
        let (cell, origin) = (self.cell?, self.cache.origin()?);
        let (col, row) = self.cache.cursor().pos?;
        let text = self.preedit.as_deref().unwrap_or_default();
        let cols = u16::try_from(self.cache.row_chars(row).len()).unwrap_or(u16::MAX);
        let (start, width) = preedit_span(text, &range, col, cols);
        let at = origin
            + point(
                px(cell.width * f32::from(start)),
                px(cell.height * f32::from(row)),
            );
        Some(Bounds::new(
            at,
            size(px(cell.width * f32::from(width)), px(cell.height)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        _: gpui::Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

/// Pinta o texto em composição a partir do cursor: fundo do terminal por
/// baixo (cobre o que estava lá), texto sublinhado na cor do texto e uma
/// barra fina no fim (onde o texto confirmado vai entrar).
pub(super) fn paint_preedit(
    text: &str,
    cache: &super::cache::RenderCache,
    (font, cell): (&super::font::TermFont, super::metrics::CellSize),
    window: &mut Window,
    cx: &mut gpui::App,
) {
    let (Some(origin), Some((col, row))) = (cache.origin(), cache.cursor().pos) else {
        return;
    };
    let cols = u16::try_from(cache.row_chars(row).len()).unwrap_or(u16::MAX);
    let (start, width) = preedit_span(text, &(0..usize::MAX), col, cols);
    let at = origin
        + point(
            px(cell.width * f32::from(start)),
            px(cell.height * f32::from(row)),
        );
    let full = size(px(cell.width * f32::from(width)), px(cell.height));
    let fg = super::cache::hsla(cache.foreground());
    window.paint_quad(gpui::fill(Bounds::new(at, full), cache.background()));
    let run = gpui::TextRun {
        len: text.len(),
        font: font.font(false, false),
        color: fg,
        background_color: None,
        underline: Some(gpui::UnderlineStyle {
            color: Some(fg),
            thickness: px(1.0),
            wavy: false,
        }),
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.to_owned().into(), px(font.size), &[run], None);
    let _ = line.paint(at, px(cell.height), gpui::TextAlign::Left, None, window, cx);
    let bar = point(at.x + full.width, at.y);
    window.paint_quad(gpui::fill(Bounds::new(bar, size(px(2.0), full.height)), fg));
}

/// Colunas que o texto antes de `utf16` (offset em UTF-16, como o IME
/// conta) ocupa na grade: grafema largo (CJK, emoji) = 2.
#[must_use]
pub fn columns_before(text: &str, utf16: usize) -> u16 {
    let mut units = 0;
    let mut cols = 0usize;
    for g in text.graphemes(true) {
        if units >= utf16 {
            break;
        }
        units += g.encode_utf16().count();
        cols += g.width().max(1);
    }
    u16::try_from(cols).unwrap_or(u16::MAX)
}

/// Coluna inicial e largura (≥ 1) do trecho `range` (UTF-16) do texto em
/// composição desenhado a partir de `cursor_col`, sem passar da última
/// coluna da grade (`cols`).
#[must_use]
pub fn preedit_span(text: &str, range: &Range<usize>, cursor_col: u16, cols: u16) -> (u16, u16) {
    let last = cols.saturating_sub(1);
    let start = cursor_col
        .saturating_add(columns_before(text, range.start))
        .min(last);
    let end = cursor_col
        .saturating_add(columns_before(text, range.end))
        .min(cols);
    (start, end.saturating_sub(start).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colunas_contam_largos_em_dobro_e_utf16() {
        assert_eq!(columns_before("abc", 2), 2);
        // 日本 = 2 unidades UTF-16, 4 colunas.
        assert_eq!(columns_before("日本語", 2), 4);
        assert_eq!(columns_before("日本語", 99), 6);
        // Emoji fora do BMP: 2 unidades UTF-16, 2 colunas.
        assert_eq!(columns_before("😀a", 2), 2);
        assert_eq!(columns_before("ação", 4), 4);
    }

    #[test]
    fn trecho_do_candidato_a_partir_do_cursor_sem_passar_da_grade() {
        assert_eq!(preedit_span("にほん", &(0..0), 10, 80), (10, 1));
        assert_eq!(preedit_span("にほん", &(1..3), 10, 80), (12, 4));
        // Perto da borda direita: começa na última coluna e não passa.
        assert_eq!(preedit_span("にほん", &(2..3), 78, 80), (79, 1));
    }
}
