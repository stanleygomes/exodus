//! IME e texto digitado (`EntityInputHandler`): o sistema fala em UTF-16;
//! o modelo, em bytes UTF-8. O texto em composição fica marcado
//! (sublinhado) até ser confirmado.

use std::ops::Range;

use gpui::{
    Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window, point, px, size,
};

use super::view::TextEditor;

impl TextEditor {
    fn utf8_range(&self, r: &Range<usize>) -> Range<usize> {
        let b = self.model.buffer();
        b.offset_of_utf16(r.start)..b.offset_of_utf16(r.end)
    }

    fn utf16_range(&self, r: &Range<usize>) -> Range<usize> {
        let b = self.model.buffer();
        b.utf16_of(r.start)..b.utf16_of(r.end)
    }

    /// Retângulo do caractere em `offset`, em coordenadas da janela.
    fn caret_bounds(&self, offset: usize) -> Option<Bounds<Pixels>> {
        let text = self.text_bounds?;
        let lh = self.style.line_height;
        let row = self.layout.row_of(self.model.buffer(), offset) as f32;
        let x = self.layout.x_of(self.model.buffer(), offset) - self.scroll_x;
        Some(Bounds::new(
            point(
                text.origin.x + px(x),
                text.origin.y + px(row * lh - self.scroll_y),
            ),
            size(px(self.style.font_size * 0.6), px(lh)),
        ))
    }
}

impl EntityInputHandler for TextEditor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let r = self.utf8_range(&range);
        actual.replace(self.utf16_range(&r));
        Some(self.model.buffer().slice(r))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let sel = self.model.selection();
        Some(UTF16Selection {
            range: self.utf16_range(&sel.range()),
            reversed: sel.reversed(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.model.marked().map(|m| self.utf16_range(&m))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let composing = self.model.composing();
        self.model.unmark();
        if composing {
            cx.emit(super::EditorEvent::Changed);
        }
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let version = self.model.version();
        match range.map(|r| self.utf8_range(&r)) {
            Some(r) => self.model.replace(r, text),
            None => self.model.insert(text),
        }
        self.goal_x = None;
        self.after_change(version, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        inner: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let version = self.model.version();
        let range = range
            .map(|r| self.utf8_range(&r))
            .or_else(|| self.model.marked())
            .unwrap_or_else(|| self.model.selection().range());
        // A seleção interna vem em UTF-16 relativa ao texto novo.
        let inner = inner.map(|r| utf16_to_utf8(text, r.start)..utf16_to_utf8(text, r.end));
        self.model.replace_marked(range, text, inner);
        self.after_change(version, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let r = self.utf8_range(&range);
        self.caret_bounds(r.start)
    }

    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let at = self.offset_at(p);
        Some(self.model.buffer().utf16_of(at))
    }
}

/// Posição UTF-16 dentro de `text` → bytes.
fn utf16_to_utf8(text: &str, utf16: usize) -> usize {
    let mut count = 0;
    for (i, c) in text.char_indices() {
        if count >= utf16 {
            return i;
        }
        count += c.len_utf16();
    }
    text.len()
}
