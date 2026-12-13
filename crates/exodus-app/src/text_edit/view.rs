//! A vista GPUI do editor: junta modelo, quebra de linha e realce, recebe
//! teclas e mouse (`input.rs`), IME (`ime.rs`) e desenha (`element.rs`).

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, SharedString, Styled, Window, div,
};

use super::element::EditorElement;
use super::highlight::{Highlighter, Span};
use super::keys::Command;
use super::layout::Layout;
use super::model::TextModel;

/// Fonte, cores e medidas do editor (`0xRRGGBBAA`).
#[derive(Debug, Clone)]
pub struct EditorStyle {
    /// Família da fonte (mono: a quebra mede caractere a caractere).
    pub font_family: SharedString,
    /// Tamanho da fonte em pixels lógicos.
    pub font_size: f32,
    /// Altura da linha.
    pub line_height: f32,
    /// Margem interna.
    pub padding: f32,
    /// Fundo (o editor é sempre opaco).
    pub background: u32,
    /// Texto padrão.
    pub text: u32,
    /// Cursor.
    pub caret: u32,
    /// Fundo da seleção.
    pub selection: u32,
    /// Texto mostrado com o editor vazio.
    pub placeholder: Option<SharedString>,
    /// Cor do texto de exemplo.
    pub placeholder_color: u32,
    /// O que o Tab insere.
    pub indent: &'static str,
    /// Campo de uma linha: Enter avisa `Submit` e colar junta as linhas.
    pub single_line: bool,
}

/// O que o editor avisa a quem o usa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorEvent {
    /// O texto mudou (digitação, colar, desfazer...).
    Changed,
    /// Esc com o foco no editor.
    Escape,
    /// Enter num campo de uma linha.
    Submit,
}

/// Unidade da seleção com o mouse (clique simples, duplo, triplo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DragUnit {
    Char,
    Word,
    Line,
}

/// O editor de texto reutilizável (notas; base do editor do M12).
pub struct TextEditor {
    pub(super) model: TextModel,
    pub(super) layout: Layout,
    pub(super) style: EditorStyle,
    pub(super) highlighter: Box<dyn Highlighter>,
    pub(super) spans: Vec<Vec<Span>>,
    pub(super) spans_version: Option<u64>,
    pub(super) focus: FocusHandle,
    pub(super) scroll_y: f32,
    /// Levar o cursor para a área visível no próximo desenho.
    pub(super) autoscroll: bool,
    /// Área do texto (já sem a margem) no último desenho.
    pub(super) text_bounds: Option<Bounds<Pixels>>,
    /// X que ↑/↓ tentam manter.
    pub(super) goal_x: Option<f32>,
    pub(super) drag: Option<DragUnit>,
    /// O que o clique selecionou (palavra/linha), mantido ao arrastar.
    pub(super) drag_origin: std::ops::Range<usize>,
}

impl EventEmitter<EditorEvent> for TextEditor {}

impl TextEditor {
    /// Editor com `text`, o estilo e o realce dados.
    pub fn new(
        text: &str,
        style: EditorStyle,
        highlighter: Box<dyn Highlighter>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            model: TextModel::new(text),
            layout: Layout::default(),
            style,
            highlighter,
            spans: Vec::new(),
            spans_version: None,
            focus: cx.focus_handle(),
            scroll_y: 0.0,
            autoscroll: false,
            text_bounds: None,
            goal_x: None,
            drag: None,
            drag_origin: 0..0,
        }
    }

    /// O modelo (texto, seleção).
    #[must_use]
    pub const fn model(&self) -> &TextModel {
        &self.model
    }

    /// O texto inteiro.
    #[must_use]
    pub fn text(&self) -> String {
        self.model.text()
    }

    /// Troca o texto (recarga de fora): dá para desfazer, não avisa
    /// `Changed`.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.set_text(text);
        cx.notify();
    }

    /// Outro documento: texto novo, sem histórico, no topo.
    pub fn reset(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.reset(text);
        self.scroll_y = 0.0;
        self.goal_x = None;
        cx.notify();
    }

    /// Troca o texto de exemplo (campo que muda de função).
    pub fn set_placeholder(&mut self, text: impl Into<SharedString>) {
        self.style.placeholder = Some(text.into());
    }

    /// Seleciona o texto todo.
    pub fn select_all_text(&mut self) {
        self.model.select_all();
    }

    /// Põe o foco no editor.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Executa um comando de teclado.
    pub(super) fn run(&mut self, cmd: Command, window: &mut Window, cx: &mut Context<Self>) {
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
        let head = self.model.selection().head;
        let buf = self.model.buffer();
        let (to, extend) = match cmd {
            Command::Left { extend, word } => {
                self.model.move_left(extend, word);
                return true;
            }
            Command::Right { extend, word } => {
                self.model.move_right(extend, word);
                return true;
            }
            Command::Up { extend } => (self.vertical(-1), extend),
            Command::Down { extend } => (self.vertical(1), extend),
            Command::PageUp { extend } => (self.vertical(-self.page_rows()), extend),
            Command::PageDown { extend } => (self.vertical(self.page_rows()), extend),
            Command::Home { extend, doc } if doc => (0, extend),
            Command::End { extend, doc } if doc => (buf.len(), extend),
            Command::Home { extend, .. } => (self.layout.row_bounds(buf, head).start, extend),
            Command::End { extend, .. } => (self.layout.row_bounds(buf, head).end, extend),
            _ => return false,
        };
        self.model.move_to(to, extend);
        true
    }

    fn edit(&mut self, cmd: Command, cx: &mut Context<Self>) {
        match cmd {
            Command::Backspace { word } => self.model.backspace(word),
            Command::Delete { word } => self.model.delete(word),
            Command::Newline if !self.style.single_line => self.model.paste("\n"),
            Command::Indent if !self.style.single_line => self.model.insert(self.style.indent),
            Command::SelectAll => self.model.select_all(),
            Command::Copy => self.copy(cx),
            Command::Cut => {
                if let Some(text) = self.model.cut() {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                }
            }
            Command::Paste => {
                if let Some(mut text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    if self.style.single_line {
                        text = text.replace(['\r', '\n'], " ");
                    }
                    self.model.paste(&text);
                }
            }
            Command::Undo => {
                self.model.undo();
            }
            Command::Redo => {
                self.model.redo();
            }
            _ => {}
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.model.selected_text() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }

    fn vertical(&mut self, delta: isize) -> usize {
        let buf = self.model.buffer();
        let head = self.model.selection().head;
        let goal = *self
            .goal_x
            .get_or_insert_with(|| self.layout.x_of(buf, head));
        self.layout.vertical(buf, head, delta, goal)
    }

    fn page_rows(&self) -> isize {
        let h = self.text_bounds.map_or(0.0, |b| f32::from(b.size.height));
        ((h / self.style.line_height) as isize - 1).max(1)
    }
}

impl Focusable for TextEditor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("text-editor")
            .key_context("TextEditor")
            .track_focus(&self.focus)
            .size_full()
            .bg(super::rgba_color(self.style.background))
            .cursor(gpui::CursorStyle::IBeam)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(EditorElement::new(cx.entity()))
    }
}
