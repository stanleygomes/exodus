//! Modelo do editor, sem GPUI: texto, seleção, desfazer e o trecho em
//! composição do IME. Tudo em bytes UTF-8; o que depende de onde a linha
//! quebra na tela (subir/descer, Home/End visuais) fica no `layout`.

use std::ops::Range;

use super::buffer::Buffer;
use super::history::{Edit, History};

/// Seleção: `anchor` fica parado, `head` é o cursor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    /// Onde a seleção começou.
    pub anchor: usize,
    /// O cursor.
    pub head: usize,
}

impl Selection {
    /// Só o cursor, em `at`.
    #[must_use]
    pub const fn caret(at: usize) -> Self {
        Self {
            anchor: at,
            head: at,
        }
    }

    /// Intervalo em ordem.
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Nada selecionado?
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// O cursor está no começo (seleção de trás para a frente)?
    #[must_use]
    pub const fn reversed(&self) -> bool {
        self.head < self.anchor
    }
}

/// Texto + seleção + histórico.
#[derive(Debug, Clone, Default)]
pub struct TextModel {
    buffer: Buffer,
    sel: Selection,
    history: History,
    marked: Option<Range<usize>>,
    version: u64,
}

impl TextModel {
    /// Modelo com `text` e o cursor no começo.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            buffer: Buffer::new(text),
            ..Self::default()
        }
    }

    /// O texto.
    #[must_use]
    pub const fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// O texto inteiro, como `String`.
    #[must_use]
    pub fn text(&self) -> String {
        self.buffer.text()
    }

    /// Sobe a cada mudança de texto (para caches).
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// A seleção.
    #[must_use]
    pub const fn selection(&self) -> Selection {
        self.sel
    }

    /// Trecho em composição do IME.
    #[must_use]
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }

    /// Troca a seleção (ajustada ao texto); fecha o grupo do desfazer.
    pub fn select(&mut self, sel: Selection) {
        let sel = Selection {
            anchor: self.buffer.clamp(sel.anchor),
            head: self.buffer.clamp(sel.head),
        };
        if sel != self.sel {
            self.history.seal();
        }
        self.sel = sel;
    }

    /// Leva o cursor a `offset`; `extend` mantém a âncora (Shift).
    pub fn move_to(&mut self, offset: usize, extend: bool) {
        let anchor = if extend { self.sel.anchor } else { offset };
        self.select(Selection {
            anchor,
            head: offset,
        });
    }

    /// Texto selecionado, se houver.
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        (!self.sel.is_empty()).then(|| self.buffer.slice(self.sel.range()))
    }

    /// Troca `range` por `text` e põe o cursor no fim do que entrou.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let before = self.sel;
        let removed = self.buffer.slice(range.clone());
        let gone = self.buffer.replace(range, text);
        let end = gone.start + text.len();
        self.sel = Selection::caret(end);
        self.marked = None;
        self.version += 1;
        self.history.record(Edit {
            at: gone.start,
            removed,
            inserted: text.to_owned(),
            before,
            after: self.sel,
        });
    }

    /// Digita `text` no lugar da seleção (ou do trecho em composição).
    pub fn insert(&mut self, text: &str) {
        let range = self.marked.clone().unwrap_or_else(|| self.sel.range());
        self.replace(range, text);
    }

    /// Composição do IME: troca `range` por `text` e marca o que entrou;
    /// `inner` é a seleção dentro do texto novo (bytes relativos).
    pub fn replace_marked(&mut self, range: Range<usize>, text: &str, inner: Option<Range<usize>>) {
        self.replace(range, text);
        let start = self.sel.head - text.len();
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        if let Some(inner) = inner {
            let clamp = |n: usize| start + n.min(text.len());
            self.sel = Selection {
                anchor: clamp(inner.start),
                head: clamp(inner.end),
            };
        }
    }

    /// Confirma a composição (o texto fica como está).
    pub fn unmark(&mut self) {
        self.marked = None;
    }

    /// Backspace (`word` = Ctrl: a palavra anterior).
    pub fn backspace(&mut self, word: bool) {
        if self.sel.is_empty() {
            let head = self.sel.head;
            let to = if word {
                self.buffer.prev_word(head)
            } else {
                self.buffer.prev_grapheme(head)
            };
            self.sel.anchor = to;
        }
        if !self.sel.is_empty() {
            self.insert("");
        }
    }

    /// Delete (`word` = Ctrl: até o fim da palavra).
    pub fn delete(&mut self, word: bool) {
        if self.sel.is_empty() {
            let head = self.sel.head;
            let to = if word {
                self.buffer.next_word(head)
            } else {
                self.buffer.next_grapheme(head)
            };
            self.sel.anchor = to;
        }
        if !self.sel.is_empty() {
            self.insert("");
        }
    }

    /// Esquerda: com seleção (sem Shift) vai ao começo dela.
    pub fn move_left(&mut self, extend: bool, word: bool) {
        let to = match () {
            () if !extend && !self.sel.is_empty() && !word => self.sel.range().start,
            () if word => self.buffer.prev_word(self.sel.head),
            () => self.buffer.prev_grapheme(self.sel.head),
        };
        self.move_to(to, extend);
    }

    /// Direita: com seleção (sem Shift) vai ao fim dela.
    pub fn move_right(&mut self, extend: bool, word: bool) {
        let to = match () {
            () if !extend && !self.sel.is_empty() && !word => self.sel.range().end,
            () if word => self.buffer.next_word(self.sel.head),
            () => self.buffer.next_grapheme(self.sel.head),
        };
        self.move_to(to, extend);
    }

    /// Seleciona tudo.
    pub fn select_all(&mut self) {
        self.select(Selection {
            anchor: 0,
            head: self.buffer.len(),
        });
    }

    /// Seleciona a palavra em `offset` (duplo clique).
    pub fn select_word(&mut self, offset: usize) {
        let w = self.buffer.word_at(offset);
        self.select(Selection {
            anchor: w.start,
            head: w.end,
        });
    }

    /// Seleciona a linha lógica de `offset`, com a quebra (triplo clique).
    pub fn select_line(&mut self, offset: usize) {
        let line = self.buffer.line_of(offset);
        let start = self.buffer.line_range(line).start;
        let next = self.buffer.line_range(line + 1).start;
        let end = if next > start {
            next
        } else {
            self.buffer.len()
        };
        self.select(Selection {
            anchor: start,
            head: end,
        });
    }

    /// Recorta: devolve o texto e apaga.
    pub fn cut(&mut self) -> Option<String> {
        let text = self.selected_text()?;
        self.history.seal();
        self.insert("");
        self.history.seal();
        Some(text)
    }

    /// Cola (um passo próprio no desfazer).
    pub fn paste(&mut self, text: &str) {
        self.history.seal();
        self.insert(text);
        self.history.seal();
    }

    /// Troca o texto todo (recarga de fora), dá para desfazer. O cursor
    /// fica onde estava, ajustado ao texto novo.
    pub fn set_text(&mut self, text: &str) {
        if self.buffer.text() == text {
            return;
        }
        let keep = self.sel;
        self.history.seal();
        self.replace(0..self.buffer.len(), text);
        self.history.seal();
        self.marked = None;
        self.select(keep);
    }

    /// Texto novo sem histórico (abrir outro documento).
    pub fn reset(&mut self, text: &str) {
        self.buffer = Buffer::new(text);
        self.sel = Selection::default();
        self.history.clear();
        self.marked = None;
        self.version += 1;
    }

    /// Desfaz o último passo; `false` se não havia.
    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.history.pop_undo() else {
            return false;
        };
        self.apply(&edit.inverse());
        true
    }

    /// Refaz o último desfeito; `false` se não havia.
    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.history.pop_redo() else {
            return false;
        };
        self.apply(&edit);
        true
    }

    fn apply(&mut self, edit: &Edit) {
        let end = edit.at + edit.removed.len();
        self.buffer.replace(edit.at..end, &edit.inserted);
        self.sel = edit.after;
        self.marked = None;
        self.version += 1;
    }
}
