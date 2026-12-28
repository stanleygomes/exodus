//! A vista GPUI do editor: junta modelo, quebra de linha e realce, recebe
//! teclas e mouse (`input.rs`, `commands.rs`), IME (`ime.rs`) e desenha
//! (`element.rs`, `gutter.rs`).

use std::ops::Range;

use gpui::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, SharedString, Styled, Window, div,
};

use super::element::EditorElement;
use super::highlight::{Highlighter, Span};
use super::layout::Layout;
use super::model::TextModel;
use super::ops::CommentStyle;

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
    /// Editor de código (números de linha, recuo automático...).
    pub code: Option<CodeOptions>,
}

impl EditorStyle {
    /// Uma cor do estilo para pintar. No modo código as cores vêm do tema
    /// do terminal e valem como estão; nos campos e nas notas são tokens
    /// da casca e seguem o modo claro/escuro (`theme::color`, ao vivo).
    #[must_use]
    pub fn paint(&self, rgba_hex: u32) -> gpui::Hsla {
        if self.code.is_some() {
            super::rgba_color(rgba_hex)
        } else {
            crate::app::theme::color(rgba_hex)
        }
    }
}

/// O que muda no modo editor de código (cores `0xRRGGBBAA`).
#[derive(Debug, Clone)]
pub struct CodeOptions {
    /// Números de linha.
    pub gutter_text: u32,
    /// Número da linha do cursor.
    pub gutter_current: u32,
    /// Fundo da linha do cursor.
    pub current_line: u32,
    /// Marca do git: linha nova.
    pub added: u32,
    /// Marca do git: linha alterada.
    pub modified: u32,
    /// Marca do git: linhas apagadas aqui.
    pub removed: u32,
    /// Guias de recuo.
    pub guide: u32,
    /// Moldura do par do parêntese do cursor.
    pub bracket: u32,
    /// Fundo das ocorrências da busca.
    pub found: u32,
    /// Fundo da ocorrência atual.
    pub found_current: u32,
    /// Como comentar uma linha (Ctrl+/); `None` = a linguagem não tem.
    pub comment: Option<CommentStyle>,
    /// Depois destes, o Enter recua um nível a mais.
    pub openers: &'static str,
    /// Atalhos vêm do mapa redefinível (quem usa trata desfazer,
    /// Home/End, PgUp...): o editor não os pega sozinho.
    pub keymap_driven: bool,
}

/// Marca do git na margem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineMark {
    /// Linha nova.
    Added,
    /// Linha alterada.
    Modified,
    /// Linhas apagadas logo abaixo desta.
    Removed,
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

/// O editor de texto reutilizável (notas, campos e o editor de arquivos).
pub struct TextEditor {
    pub(super) model: TextModel,
    pub(super) layout: Layout,
    pub(super) style: EditorStyle,
    pub(super) highlighter: Box<dyn Highlighter>,
    /// Realce das linhas a partir de `spans_first`.
    pub(super) spans: Vec<Vec<Span>>,
    pub(super) spans_first: usize,
    /// Versão e linhas do realce guardado.
    pub(super) spans_key: Option<(u64, Range<usize>)>,
    pub(super) focus: FocusHandle,
    pub(super) scroll_y: f32,
    pub(super) scroll_x: f32,
    /// Levar o cursor para a área visível no próximo desenho.
    pub(super) autoscroll: bool,
    /// Área do texto (já sem a margem e os números) no último desenho.
    pub(super) text_bounds: Option<Bounds<Pixels>>,
    /// X que ↑/↓ tentam manter.
    pub(super) goal_x: Option<f32>,
    pub(super) drag: Option<DragUnit>,
    /// O que o clique selecionou (palavra/linha), mantido ao arrastar.
    pub(super) drag_origin: Range<usize>,
    /// Quebra de linha ligada.
    pub(super) wrap: bool,
    /// Marcas do git por linha, em ordem.
    pub(super) marks: Vec<(usize, LineMark)>,
    /// Fundos extras (ocorrências da busca), em ordem, e qual é a atual.
    pub(super) found: Vec<Range<usize>>,
    pub(super) found_current: Option<usize>,
    /// Só leitura (arquivo grande ou binário).
    pub(super) read_only: bool,
    /// Cursor piscante (timer só com foco).
    pub(super) blink: super::blink::CaretBlink,
    /// Versão, degrau e caractere do recuo (guias).
    pub(super) guide_cache: Option<(u64, usize, char)>,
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
            wrap: style.code.is_none(),
            style,
            highlighter,
            spans: Vec::new(),
            spans_first: 0,
            spans_key: None,
            focus: cx.focus_handle(),
            scroll_y: 0.0,
            scroll_x: 0.0,
            autoscroll: false,
            text_bounds: None,
            goal_x: None,
            drag: None,
            drag_origin: 0..0,
            marks: Vec::new(),
            found: Vec::new(),
            found_current: None,
            read_only: false,
            blink: super::blink::CaretBlink::default(),
            guide_cache: None,
        }
    }

    /// O modelo (texto, seleção).
    #[must_use]
    pub const fn model(&self) -> &TextModel {
        &self.model
    }

    /// Muda o modelo (busca, ir para linha, operações) e avisa como uma
    /// edição: rola até o cursor e emite `Changed` se o texto mudou.
    pub fn edit_model(
        &mut self,
        f: impl FnOnce(&mut TextModel),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let version = self.model.version();
        f(&mut self.model);
        self.after_change(version, window, cx);
    }

    /// Trocas vindas de fora (a limpeza ao salvar), sem janela: o cursor
    /// segue o texto e o passo entra no desfazer.
    pub fn apply_edits(
        &mut self,
        edits: Vec<(std::ops::Range<usize>, String)>,
        cx: &mut Context<Self>,
    ) {
        if edits.is_empty() {
            return;
        }
        self.model.transact(edits, super::model::After::Follow);
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    /// O texto foi gravado: some o "modificado".
    pub fn mark_saved(&mut self, cx: &mut Context<Self>) {
        self.model.mark_saved();
        cx.notify();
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

    /// Recarga de fora sem edição local: texto novo sem histórico, o
    /// cursor e a rolagem ficam (não avisa `Changed`).
    pub fn replace_clean(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.replace_clean(text);
        cx.notify();
    }

    /// Troca o realce (o de sintaxe chega de uma tarefa de fundo). As
    /// trocas do diário até aqui já estão no texto que ele viu.
    pub fn set_highlighter(&mut self, highlighter: Box<dyn Highlighter>, cx: &mut Context<Self>) {
        let _ = self.model.take_changes();
        self.highlighter = highlighter;
        self.spans_key = None;
        cx.notify();
    }

    /// Outro documento: texto novo, sem histórico, no topo.
    pub fn reset(&mut self, text: &str, cx: &mut Context<Self>) {
        self.model.reset(text);
        self.scroll_y = 0.0;
        self.scroll_x = 0.0;
        self.goal_x = None;
        cx.notify();
    }

    /// Estilo em uso.
    #[must_use]
    pub const fn style(&self) -> &EditorStyle {
        &self.style
    }

    /// Troca o estilo (o tema do terminal mudou com a aba aberta).
    pub fn set_style(&mut self, style: EditorStyle, cx: &mut Context<Self>) {
        let font_changed = style.font_family != self.style.font_family
            || (style.font_size - self.style.font_size).abs() > f32::EPSILON;
        if font_changed {
            // Larguras e quebras eram da fonte antiga.
            self.layout = Layout::default();
        }
        self.style = style;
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

    /// Quebra de linha ligada?
    #[must_use]
    pub const fn wraps(&self) -> bool {
        self.wrap
    }

    /// Liga ou desliga a quebra de linha.
    pub fn set_wrap(&mut self, wrap: bool, cx: &mut Context<Self>) {
        self.wrap = wrap;
        self.scroll_x = 0.0;
        self.autoscroll = true;
        cx.notify();
    }

    /// Marcas do git (linha → tipo).
    pub fn set_marks(&mut self, mut marks: Vec<(usize, LineMark)>, cx: &mut Context<Self>) {
        marks.sort_by_key(|(l, _)| *l);
        self.marks = marks;
        cx.notify();
    }

    /// Ocorrências da busca para destacar e a atual.
    pub fn set_found(
        &mut self,
        found: Vec<Range<usize>>,
        current: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        self.found = found;
        self.found_current = current;
        cx.notify();
    }

    /// Só leitura (digitar e colar não fazem nada).
    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    /// Leva a linha do cursor para o meio da área visível no próximo
    /// desenho (ir para linha, abrir na linha).
    pub fn center_cursor(&mut self, cx: &mut Context<Self>) {
        let row = self
            .layout
            .row_of(self.model.buffer(), self.model.selection().head);
        let h = self.text_bounds.map_or(400.0, |b| f32::from(b.size.height));
        self.scroll_y = (row as f32 * self.style.line_height - h / 2.0).max(0.0);
        self.autoscroll = true;
        cx.notify();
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
            .bg(self.style.paint(self.style.background))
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
