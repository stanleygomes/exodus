//! Entrada: teclado, colar/copiar, mouse (seleção ou repasse ao programa),
//! rolagem e pedido de resize.

use std::time::Duration;

use exodus_term::GridPos;
use gpui::{
    AppContext, ClipboardItem, Context, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Window,
};
use serde_json::{Value, json};

use super::TerminalView;
use super::keys::{self, Shortcut};
use super::selection::{Drag, Unit};

/// Espera antes de mandar o resize (arrastar a borda gera dezenas).
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(60);

impl TerminalView {
    pub(super) fn on_key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        match keys::shortcut(&e.keystroke) {
            Some(Shortcut::Copy) => return self.copy(cx),
            Some(Shortcut::Paste) => return self.paste(cx),
            None => {}
        }
        if is_modifier_only(&e.keystroke.key) {
            return;
        }
        self.send_key(&keys::to_key_input(&e.keystroke, e.is_held), cx);
    }

    /// Manda uma tecla; volta ao fim da tela e limpa a seleção.
    pub(super) fn send_key(&mut self, key: &exodus_proto::KeyInput, cx: &mut Context<Self>) {
        let Some(link) = &self.link else { return };
        let fut = link
            .control
            .key(&link.target.session, Some(&link.target.block), key);
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "client.key falhou");
            }
        })
        .detach();
        self.term.scroll_to_bottom();
        if self.drag.take().is_some() || self.has_selection() {
            let _ = self.term.clear_selection();
        }
        cx.notify();
    }

    fn has_selection(&self) -> bool {
        self.term.selection_text().ok().flatten().is_some()
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        match self.term.selection_text() {
            Ok(Some(text)) if !text.is_empty() => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
            Ok(_) => {}
            Err(e) => tracing::warn!(error = %e, "copiar falhou"),
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
            return;
        };
        self.send_event(json!({ "type": "paste", "payload": { "text": text } }), cx);
        self.term.scroll_to_bottom();
        cx.notify();
    }

    /// `block.event` (colar, mouse, roda).
    fn send_event(&self, event: Value, cx: &mut Context<Self>) {
        let Some(link) = &self.link else { return };
        let fut = link
            .control
            .block_event(&link.target.session, &link.target.block, event);
        cx.background_spawn(async move {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "block.event falhou");
            }
        })
        .detach();
    }

    /// O programa quer o mouse (e Shift não está segurando a seleção local).
    fn program_wants_mouse(&self, m: &Modifiers) -> bool {
        !m.shift && self.term.mouse_tracking().unwrap_or(false)
    }

    fn cell_at(&self, p: Point<Pixels>) -> Option<GridPos> {
        let (cell, origin) = (self.cell?, self.cache.origin()?);
        let (cols, rows) = self.term.size().ok()?;
        let x = f32::from(p.x - origin.x);
        let y = f32::from(p.y - origin.y);
        Some(cell.cell_at(x, y, cols, rows))
    }

    fn row_chars(&self, row: u16) -> Vec<char> {
        self.cache.row_chars(row)
    }

    pub(super) fn on_left_down(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.focus(&self.focus, cx);
        let Some(at) = self.cell_at(e.position) else {
            return;
        };
        if self.program_wants_mouse(&e.modifiers) {
            return self.send_mouse("press", e.button, at, &e.modifiers, cx);
        }
        let cols = self.term.size().map_or(0, |s| s.0);
        let drag = Drag::start(
            Unit::from_clicks(e.click_count),
            at,
            &self.row_chars(at.row),
            cols,
        );
        if drag.moved {
            let (a, b) = drag.extend(at, &self.row_chars(at.row), cols);
            let _ = self.term.select(a, b, false);
        } else {
            let _ = self.term.clear_selection();
        }
        self.drag = Some(drag);
        cx.notify();
    }

    pub(super) fn on_other_down(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.focus(&self.focus, cx);
        if let Some(at) = self.cell_at(e.position)
            && self.program_wants_mouse(&e.modifiers)
        {
            self.send_mouse("press", e.button, at, &e.modifiers, cx);
        }
    }

    pub(super) fn on_mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            if let Ok(Some(text)) = self.term.selection_text() {
                cx.write_to_primary(ClipboardItem::new_string(text));
            }
            return;
        }
        if let Some(at) = self.cell_at(e.position)
            && self.program_wants_mouse(&e.modifiers)
        {
            self.send_mouse("release", e.button, at, &e.modifiers, cx);
        }
    }

    pub(super) fn on_mouse_move(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.cell_at(e.position) else {
            return;
        };
        if let Some(mut drag) = self.drag {
            let cols = self.term.size().map_or(0, |s| s.0);
            let (a, b) = drag.extend(at, &self.row_chars(at.row), cols);
            if drag.moved || a != b {
                drag.moved = true;
                let _ = self.term.select(a, b, false);
                cx.notify();
            }
            self.drag = Some(drag);
        } else if let Some(button) = e.pressed_button
            && self.program_wants_mouse(&e.modifiers)
        {
            self.send_mouse("motion", button, at, &e.modifiers, cx);
        }
    }

    fn send_mouse(
        &self,
        action: &str,
        b: MouseButton,
        at: GridPos,
        m: &Modifiers,
        cx: &mut Context<Self>,
    ) {
        let payload = mouse_payload(action, b, at, m);
        self.send_event(json!({ "type": "mouse", "payload": payload }), cx);
    }

    pub(super) fn on_scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let lines = match e.delta {
            ScrollDelta::Lines(p) => p.y,
            ScrollDelta::Pixels(p) => f32::from(p.y) / self.cell.map_or(16.0, |c| c.height),
        };
        let to_program =
            self.program_wants_mouse(&e.modifiers) || self.term.alt_screen().unwrap_or(false);
        if to_program {
            if let Some(at) = self.cell_at(e.position) {
                // GPUI: positivo = conteúdo desce (rolar para cima); o Rex
                // segue o DOM (positivo = para baixo).
                let payload = wheel_payload(-lines, at, &e.modifiers);
                self.send_event(json!({ "type": "wheel", "payload": payload }), cx);
            }
            return;
        }
        let whole = scroll_lines(&mut self.scroll_rest, lines);
        if whole != 0 {
            self.term.scroll(-whole);
            cx.notify();
        }
    }

    /// Pede ao servidor a grade que cabe na janela, com debounce.
    pub(super) fn request_resize(&mut self, cx: &mut Context<Self>) {
        let (Some(fit), Some(link)) = (self.fit, self.link.clone()) else {
            return;
        };
        if self.requested == Some(fit) {
            return;
        }
        self.requested = Some(fit);
        let cell_px = self.cell.map(|c| c.device_px(self.scale));
        self.resize_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RESIZE_DEBOUNCE).await;
            let still = this
                .update(cx, |v, _| v.requested == Some(fit))
                .unwrap_or(false);
            if !still {
                return;
            }
            let (cols, rows) = fit;
            tracing::debug!(cols, rows, "resize");
            let fut = link.control.resize(
                &link.target.session,
                &link.target.block,
                cols,
                rows,
                cell_px,
            );
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "resize falhou");
            }
        }));
    }
}

fn is_modifier_only(key: &str) -> bool {
    matches!(
        key,
        "shift" | "control" | "alt" | "platform" | "function" | "capslock"
    )
}

/// Acumula frações de linha (touchpad) e devolve as linhas inteiras.
pub fn scroll_lines(rest: &mut f32, delta: f32) -> isize {
    *rest += delta;
    let whole = rest.trunc();
    *rest -= whole;
    // `whole` é pequeno (uma rolada).
    #[allow(clippy::cast_possible_truncation)]
    let whole = whole as isize;
    whole
}

fn mods_str(m: &Modifiers) -> String {
    let names = [
        (m.shift, "shift"),
        (m.control, "ctrl"),
        (m.alt, "alt"),
        (m.platform, "super"),
    ];
    let on: Vec<&str> = names.iter().filter(|(b, _)| *b).map(|(_, n)| *n).collect();
    on.join("+")
}

fn button_name(b: MouseButton) -> &'static str {
    match b {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        MouseButton::Navigate(gpui::NavigationDirection::Back) => "back",
        MouseButton::Navigate(gpui::NavigationDirection::Forward) => "forward",
    }
}

/// Payload de `block.event` `mouse` (x/y em células, 0 = canto).
#[must_use]
pub fn mouse_payload(action: &str, b: MouseButton, at: GridPos, m: &Modifiers) -> Value {
    json!({
        "action": action,
        "button": button_name(b),
        "x": at.col,
        "y": at.row,
        "mods": mods_str(m),
    })
}

/// Payload de `block.event` `wheel` (linhas; positivo = para baixo).
#[must_use]
pub fn wheel_payload(lines_down: f32, at: GridPos, m: &Modifiers) -> Value {
    json!({
        "delta_x": 0.0,
        "delta_y": lines_down,
        "delta_mode": "line",
        "x": at.col,
        "y": at.row,
        "mods": mods_str(m),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payloads_de_mouse_e_roda() {
        let p = mouse_payload(
            "press",
            MouseButton::Right,
            GridPos::new(5, 3),
            &Modifiers::shift(),
        );
        assert_eq!(
            p,
            json!({"action":"press","button":"right","x":5,"y":3,"mods":"shift"})
        );
        let w = wheel_payload(3.0, GridPos::new(1, 2), &Modifiers::none());
        assert_eq!(w["delta_y"], json!(3.0));
        assert_eq!(w["delta_mode"], "line");
    }

    #[test]
    fn rolagem_acumula_fracoes() {
        let mut rest = 0.0;
        assert_eq!(scroll_lines(&mut rest, 0.4), 0);
        assert_eq!(scroll_lines(&mut rest, 0.7), 1);
        assert_eq!(scroll_lines(&mut rest, -3.2), -3);
    }
}
