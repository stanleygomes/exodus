//! Entrada: teclado, colar/copiar, mouse (seleção ou repasse ao programa),
//! rolagem e pedido de resize.

use exodus_term::GridPos;
use gpui::{
    AppContext, ClipboardItem, Context, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, Window,
};
use serde_json::{Value, json};

use super::TerminalView;
use super::keys::{self, Shortcut};
use super::paste;
use super::selection::{Drag, Unit};

impl TerminalView {
    pub(super) fn on_key_down(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.find_key(e, cx) {
            return;
        }
        let keymap = crate::settings::live::active_keymap(cx);
        match keys::shortcut(&keymap, &e.keystroke) {
            Some(Shortcut::Copy) => return self.copy(cx),
            Some(Shortcut::Paste) => return self.paste(cx),
            None => {}
        }
        if is_modifier_only(&e.keystroke.key) {
            return;
        }
        // Ctrl+V com imagem: o Exodus cola (ver `paste_image`).
        if super::paste_image::is_ctrl_v(&e.keystroke) && self.paste_image(cx) {
            return;
        }
        self.send_key(&keys::to_key_input(&e.keystroke, e.is_held), cx);
    }

    /// Manda uma tecla; volta ao fim da tela e limpa a seleção.
    pub(super) fn send_key(&mut self, key: &exodus_proto::KeyInput, cx: &mut Context<Self>) {
        self.probe.key_sent();
        self.restart_blink();
        self.dispatch_key(key, cx);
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
            self.paste_image(cx);
            return;
        };
        self.paste_text(&text, cx);
    }

    /// Imagem na área de transferência (host local): grava e cola o
    /// caminho. `false` = não havia imagem (ou o host é remoto).
    fn paste_image(&mut self, cx: &mut Context<Self>) -> bool {
        if !matches!(self.endpoint, exodus_proto::Endpoint::Unix(_)) {
            return false;
        }
        let Some(image) = super::paste_image::clipboard_image(cx) else {
            return false;
        };
        match super::paste_image::save(&image) {
            Ok(path) => self.paste_text(&path.to_string_lossy(), cx),
            Err(e) => tracing::warn!(error = %e, "imagem colada não gravou"),
        }
        true
    }

    pub(super) fn paste_text(&mut self, text: &str, cx: &mut Context<Self>) {
        // Pedaços em ordem: os pedidos vão na ordem das chamadas.
        for part in paste::chunks(text, paste::CHUNK_JSON_BYTES) {
            self.send_event(json!({ "type": "paste", "payload": { "text": part } }), cx);
        }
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

    pub(super) fn cell_at(&self, p: Point<Pixels>) -> Option<GridPos> {
        let (cell, origin) = (self.cell?, self.cache.origin()?);
        let (cols, rows) = self.term.size().ok()?;
        let x = f32::from(p.x - origin.x);
        let y = f32::from(p.y - origin.y);
        Some(cell.cell_at(x, y, cols, rows))
    }

    pub(super) fn row_chars(&self, row: u16) -> Vec<char> {
        self.cache.row_chars(row)
    }

    pub(super) fn on_left_down(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.focus(&self.focus, cx);
        if self.ctrl_click(e, cx) {
            return;
        }
        let Some(at) = self.cell_at(e.position) else {
            return;
        };
        if self.program_wants_mouse(&e.modifiers) {
            self.last_motion = Some(at);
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
            self.last_motion = Some(at);
            self.send_mouse("press", e.button, at, &e.modifiers, cx);
        } else if e.button == MouseButton::Right {
            self.path_menu_at(e, cx);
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
        self.hover_path(e.position, e.modifiers.control, cx);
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
            && self.last_motion.replace(at) != Some(at)
        {
            // Só quando muda de célula: o programa só vê células.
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
            // Linhas inteiras (o touchpad manda frações a cada evento).
            let whole = scroll_lines(&mut self.wheel_rest, lines);
            if whole != 0
                && let Some(at) = self.cell_at(e.position)
            {
                // GPUI: positivo = conteúdo desce (rolar para cima); o Rex
                // segue o DOM (positivo = para baixo).
                #[allow(clippy::cast_precision_loss)]
                let payload = wheel_payload(-(whole as f32), at, &e.modifiers);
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
