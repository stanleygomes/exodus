//! Edição básica sobre o [`TextModel`]: digitar, apagar, mover, selecionar,
//! recortar/colar e a composição do IME. Com várias seleções, cada uma
//! recebe a mesma edição (um passo só no desfazer); o IME usa só a
//! principal.

use std::ops::Range;

use super::history::Edit;
use super::model::{After, Compose, Selection, TextModel};

impl TextModel {
    /// Troca `range` por `text` e deixa um cursor só, no fim do que entrou.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        if let Some(c) = self.compose.take() {
            // Confirmação do IME: um passo só, contra o texto de antes da
            // composição (os passos intermediários não entram).
            let (at, _) = self.swap(range, text);
            let inserted = self.buffer.slice(c.at..at + text.len());
            let edit = Edit {
                at: c.at,
                removed: c.removed,
                inserted,
            };
            if edit.removed != edit.inserted {
                self.record(vec![edit], c.before);
            }
            return;
        }
        let start = self.buffer.clamp(range.start);
        let caret = Selection::caret(start + text.len());
        self.transact(vec![(range, text.to_owned())], After::Given(vec![caret]));
    }

    /// Digita `text` no lugar de cada seleção (ou do trecho em composição).
    pub fn insert(&mut self, text: &str) {
        if let Some(marked) = self.marked.clone() {
            return self.replace(marked, text);
        }
        let edits = self
            .sels
            .iter()
            .map(|s| (s.range(), text.to_owned()))
            .collect();
        self.transact(edits, After::Carets);
    }

    /// Composição do IME: troca `range` por `text` e marca o que entrou;
    /// `inner` é a seleção dentro do texto novo (bytes relativos). Não
    /// entra no desfazer até ser confirmada.
    pub fn replace_marked(&mut self, range: Range<usize>, text: &str, inner: Option<Range<usize>>) {
        let compose = match self.compose.take() {
            Some(c) => c,
            None => Compose {
                at: self.buffer.clamp(range.start),
                removed: self.buffer.slice(range.clone()),
                before: self.sels.clone(),
            },
        };
        self.swap(range, text);
        self.compose = Some(compose);
        let start = self.selection().head - text.len();
        self.marked = (!text.is_empty()).then(|| start..start + text.len());
        if let Some(inner) = inner {
            let clamp = |n: usize| start + n.min(text.len());
            self.sels = vec![Selection {
                anchor: clamp(inner.start),
                head: clamp(inner.end),
            }];
        }
    }

    /// Confirma a composição (o texto fica como está).
    pub fn unmark(&mut self) {
        let marked = self.marked.take();
        if let Some(c) = self.compose.take() {
            let end = marked.map_or(c.at, |m| m.end);
            let inserted = self.buffer.slice(c.at..end.max(c.at));
            if inserted != c.removed {
                let edit = Edit {
                    at: c.at,
                    removed: c.removed,
                    inserted,
                };
                self.record(vec![edit], c.before);
            }
        }
    }

    /// Confirma a composição do IME antes de um comando que desloca
    /// offsets (o histórico precisa do texto composto já registrado).
    pub(super) fn settle_compose(&mut self) {
        if self.compose.is_some() {
            self.unmark();
        }
    }

    /// Há texto em composição?
    #[must_use]
    pub const fn composing(&self) -> bool {
        self.compose.is_some()
    }

    /// Backspace (`word` = Ctrl: a palavra anterior), em cada seleção.
    pub fn backspace(&mut self, word: bool) {
        self.erase(|m, head| {
            if word {
                m.buffer.prev_word(head)
            } else {
                m.buffer.prev_grapheme(head)
            }
        });
    }

    /// Delete (`word` = Ctrl: até o fim da palavra), em cada seleção.
    pub fn delete(&mut self, word: bool) {
        self.erase(|m, head| {
            if word {
                m.buffer.next_word(head)
            } else {
                m.buffer.next_grapheme(head)
            }
        });
    }

    /// Apaga cada seleção, ou de `to(head)` até o cursor.
    fn erase(&mut self, to: impl Fn(&Self, usize) -> usize) {
        let edits = self
            .sels
            .iter()
            .map(|s| {
                let range = if s.is_empty() {
                    let t = to(self, s.head);
                    t.min(s.head)..t.max(s.head)
                } else {
                    s.range()
                };
                (range, String::new())
            })
            .collect();
        self.transact(edits, After::Carets);
    }

    /// Esquerda: com seleção (sem Shift) vai ao começo dela.
    pub fn move_left(&mut self, extend: bool, word: bool) {
        self.move_each(extend, |b, s| match () {
            () if !extend && !s.is_empty() && !word => s.range().start,
            () if word => b.prev_word(s.head),
            () => b.prev_grapheme(s.head),
        });
    }

    /// Direita: com seleção (sem Shift) vai ao fim dela.
    pub fn move_right(&mut self, extend: bool, word: bool) {
        self.move_each(extend, |b, s| match () {
            () if !extend && !s.is_empty() && !word => s.range().end,
            () if word => b.next_word(s.head),
            () => b.next_grapheme(s.head),
        });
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

    /// Texto de todas as seleções não vazias, uma por linha.
    #[must_use]
    pub fn copy_text(&self) -> Option<String> {
        let parts: Vec<String> = self
            .sels
            .iter()
            .filter(|s| !s.is_empty())
            .map(|s| self.buffer.slice(s.range()))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    /// Recorta: devolve o texto e apaga.
    pub fn cut(&mut self) -> Option<String> {
        let text = self.copy_text()?;
        self.history.seal();
        let edits = self
            .sels
            .iter()
            .map(|s| (s.range(), String::new()))
            .collect();
        self.transact(edits, After::Carets);
        self.history.seal();
        Some(text)
    }

    /// Cola (um passo próprio), com as quebras do arquivo. Com tantas
    /// linhas quanto cursores, cada cursor recebe uma.
    pub fn paste(&mut self, text: &str) {
        self.settle_compose();
        self.history.seal();
        // As quebras coladas seguem as do arquivo (CRLF ou LF).
        let unix = text.replace("\r\n", "\n");
        let text = match self.newline_text() {
            "\r\n" => unix.replace('\n', "\r\n"),
            _ => unix,
        };
        let text = text.as_str();
        let lines: Vec<&str> = text.lines().collect();
        if self.sels.len() > 1 && lines.len() == self.sels.len() && self.marked.is_none() {
            let edits = self
                .sels
                .iter()
                .zip(lines)
                .map(|(s, l)| (s.range(), l.to_owned()))
                .collect();
            self.transact(edits, After::Carets);
        } else {
            self.insert(text);
        }
        self.history.seal();
    }

    /// Troca o texto todo sem histórico (recarga de fora sem edição
    /// local: log que muda direto não acumula desfazer). O cursor fica
    /// onde estava, ajustado ao texto novo, e o texto conta como salvo.
    pub fn replace_clean(&mut self, text: &str) {
        let keep = self.selection();
        self.reset(text);
        let (anchor, head) = (self.buffer.clamp(keep.anchor), self.buffer.clamp(keep.head));
        self.select(Selection { anchor, head });
    }

    /// Troca o texto todo (recarga de fora), dá para desfazer. O cursor
    /// fica onde estava, ajustado ao texto novo.
    pub fn set_text(&mut self, text: &str) {
        if self.buffer.text() == text {
            return;
        }
        self.settle_compose();
        let keep = self.selection();
        self.history.seal();
        let len = self.buffer.len();
        self.transact(vec![(0..len, text.to_owned())], After::Given(vec![keep]));
        self.history.seal();
        self.marked = None;
        self.select(keep);
    }
}
