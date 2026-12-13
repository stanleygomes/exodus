//! Teclado e mouse do editor: tecla → `keys::command`; clique posiciona
//! (Shift estende, duplo = palavra, triplo = linha), arrastar seleciona
//! (rola sozinho fora da área), soltar copia para a seleção primária.

use gpui::{
    Context, KeyDownEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    ScrollEvent, Window,
};

use super::keys;
use super::model::Selection;
use super::view::{DragUnit, TextEditor};

impl TextEditor {
    pub(super) fn on_key_down(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cmd) = keys::command(&e.keystroke) else {
            return; // texto comum vai pelo input handler
        };
        let keymap = self.style.code.as_ref().is_some_and(|c| c.keymap_driven);
        if keymap && cmd.from_keymap() {
            return; // quem usa decide pelo mapa redefinível
        }
        cx.stop_propagation();
        self.run(cmd, window, cx);
    }

    /// Posição no texto sob o ponto da janela.
    pub(super) fn offset_at(&self, p: Point<Pixels>) -> usize {
        let Some(b) = self.text_bounds else {
            return 0;
        };
        let y = f32::from(p.y - b.origin.y) + self.scroll_y;
        if y < 0.0 {
            return 0;
        }
        let row = (y / self.style.line_height) as usize;
        let buf = self.model.buffer();
        if row >= self.layout.row_count() {
            return buf.len();
        }
        let x = f32::from(p.x - b.origin.x) + self.scroll_x;
        self.layout.offset_at(buf, row, x)
    }

    pub(super) fn on_mouse_down(
        &mut self,
        e: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let at = self.offset_at(e.position);
        self.goal_x = None;
        let unit = match e.click_count {
            1 => DragUnit::Char,
            2 => DragUnit::Word,
            _ => DragUnit::Line,
        };
        if e.modifiers.alt && unit == DragUnit::Char && self.style.code.is_some() {
            // Alt+clique: mais um cursor.
            self.model.add_selection(Selection::caret(at));
            self.drag = None;
            return cx.notify();
        }
        match unit {
            DragUnit::Char => self.model.move_to(at, e.modifiers.shift),
            DragUnit::Word => self.model.select_word(at),
            DragUnit::Line => self.model.select_line(at),
        }
        self.drag = Some(unit);
        self.drag_origin = self.model.selection().range();
        cx.notify();
    }

    pub(super) fn on_mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(unit) = self.drag else {
            return;
        };
        if e.pressed_button != Some(gpui::MouseButton::Left) {
            self.drag = None;
            return;
        }
        let at = self.offset_at(e.position);
        let origin = self.drag_origin.clone();
        let buf = self.model.buffer();
        // Palavra/linha: a seleção sempre contém a unidade do clique.
        let unit_of = |at: usize| match unit {
            DragUnit::Char => at..at,
            DragUnit::Word => buf.word_at(at),
            DragUnit::Line => {
                let line = buf.line_of(at);
                buf.line_range(line).start..buf.line_range(line + 1).start.max(at)
            }
        };
        let (anchor, head) = match unit {
            DragUnit::Char => (self.model.selection().anchor, at),
            _ if at < origin.start => (origin.end, unit_of(at).start),
            _ => (origin.start, unit_of(at).end.max(origin.end)),
        };
        self.model.select(Selection { anchor, head });
        self.autoscroll = true;
        cx.notify();
    }

    pub(super) fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_none() {
            return;
        }
        if let Some(text) = self.model.copy_text() {
            cx.write_to_primary(gpui::ClipboardItem::new_string(text));
        }
    }

    pub(super) fn on_scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let d = e.delta.pixel_delta(gpui::px(self.style.line_height));
        let (dx, dy) = if e.modifiers.shift {
            (d.y, gpui::px(0.0))
        } else {
            (d.x, d.y)
        };
        self.scroll_y -= f32::from(dy);
        if !self.wrap {
            self.scroll_x = (self.scroll_x - f32::from(dx)).max(0.0);
        }
        self.autoscroll = false;
        cx.stop_propagation();
        cx.notify();
    }
}
