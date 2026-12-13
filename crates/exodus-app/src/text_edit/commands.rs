//! Comandos do editor (teclado e quem o usa): navegar com cada cursor e
//! editar. Navegação vertical e Home/End seguem a quebra visual.

use gpui::{ClipboardItem, Context, Window};

use super::keys::Command;
use super::view::{EditorEvent, TextEditor};

impl TextEditor {
    /// Executa um comando (teclado ou atalho do mapa).
    pub fn run(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only && cmd.edits() {
            return;
        }
        let version = self.model.version();
        if !matches!(cmd, Command::Up { .. } | Command::Down { .. }) {
            self.goal_x = None;
        }
        if !self.navigate(cmd) {
            self.edit(cmd, cx);
        }
        match cmd {
            Command::Escape => cx.emit(EditorEvent::Escape),
            Command::Newline if self.style.single_line => cx.emit(EditorEvent::Submit),
            _ => {}
        }
        self.after_change(version, window, cx);
    }

    /// Avisa a mudança de texto, rola até o cursor e redesenha.
    pub(super) fn after_change(
        &mut self,
        version: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.model.version() != version {
            window.invalidate_character_coordinates();
            // Texto em composição só conta quando o IME confirma.
            if !self.model.composing() {
                cx.emit(EditorEvent::Changed);
            }
        }
        self.autoscroll = true;
        cx.notify();
    }

    fn navigate(&mut self, cmd: Command) -> bool {
        match cmd {
            Command::Left { extend, word } => self.model.move_left(extend, word),
            Command::Right { extend, word } => self.model.move_right(extend, word),
            Command::Up { extend } => self.vertical(-1, extend),
            Command::Down { extend } => self.vertical(1, extend),
            Command::PageUp { extend } => self.vertical(-self.page_rows(), extend),
            Command::PageDown { extend } => self.vertical(self.page_rows(), extend),
            Command::Home { extend, doc: true } => self.model.move_to(0, extend),
            Command::End { extend, doc: true } => {
                let end = self.model.buffer().len();
                self.model.move_to(end, extend);
            }
            Command::Home { extend, .. } => self.home(extend),
            Command::End { extend, .. } => {
                let layout = &self.layout;
                self.model
                    .move_each(extend, |b, s| layout.row_bounds(b, s.head).end);
            }
            _ => return false,
        }
        true
    }

    /// Home: no editor de código, primeiro vai ao começo do texto da
    /// linha (depois do recuo), e de lá à coluna 0.
    fn home(&mut self, extend: bool) {
        let layout = &self.layout;
        let code = self.style.code.is_some();
        self.model.move_each(extend, |b, s| {
            let start = layout.row_bounds(b, s.head).start;
            if !code {
                return start;
            }
            let line = b.line_range(b.line_of(s.head));
            let text = b.slice(line.clone());
            let first = line.start + (text.len() - text.trim_start().len());
            if s.head == first || first < start {
                start
            } else {
                first
            }
        });
    }

    fn edit(&mut self, cmd: Command, cx: &mut Context<Self>) {
        let code = self.style.code.clone();
        let unit = self.style.indent;
        match cmd {
            Command::Backspace { word } => self.model.backspace(word),
            Command::Delete { word } => self.model.delete(word),
            Command::Newline if self.style.single_line => {}
            Command::Newline => match &code {
                Some(c) => self.model.newline(unit, c.openers),
                None => self.model.paste("\n"),
            },
            Command::Indent if !self.style.single_line => self.model.indent(unit),
            Command::Outdent => self.model.outdent(unit),
            Command::MoveLines { up } => self.model.move_lines(up),
            Command::CopyLines { up } => self.model.duplicate_lines(up),
            Command::ToggleComment => {
                if let Some(style) = code.and_then(|c| c.comment) {
                    self.model.toggle_comment(style);
                }
            }
            Command::SelectNext => {
                self.model.select_next();
            }
            Command::ToggleWrap => self.set_wrap(!self.wrap, cx),
            Command::SelectAll => self.model.select_all(),
            Command::Copy => self.copy(cx),
            Command::Cut => {
                if let Some(text) = self.model.cut() {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            Command::Paste => self.paste(cx),
            Command::Undo => {
                self.model.undo();
            }
            Command::Redo => {
                self.model.redo();
            }
            _ => {}
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(mut text) = cx.read_from_clipboard().and_then(|c| c.text()) {
            if self.style.single_line {
                text = text.replace(['\r', '\n'], " ");
            }
            self.model.paste(&text);
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.model.copy_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// Sobe/desce `delta` linhas da tela com cada cursor; com um só,
    /// mira o X guardado.
    fn vertical(&mut self, delta: isize, extend: bool) {
        let single = self.model.selections().len() == 1;
        let goal = if single {
            let (b, head) = (self.model.buffer(), self.model.selection().head);
            Some(*self.goal_x.get_or_insert_with(|| self.layout.x_of(b, head)))
        } else {
            None
        };
        let layout = &self.layout;
        self.model.move_each(extend, |b, s| {
            let x = goal.unwrap_or_else(|| layout.x_of(b, s.head));
            layout.vertical(b, s.head, delta, x)
        });
    }

    fn page_rows(&self) -> isize {
        let h = self.text_bounds.map_or(0.0, |b| f32::from(b.size.height));
        ((h / self.style.line_height) as isize - 1).max(1)
    }
}
