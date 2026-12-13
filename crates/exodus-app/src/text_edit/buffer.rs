//! Texto do editor: uma `ropey::Rope` atrás de posições em **bytes UTF-8**
//! (a mesma unidade do `str` e dos trechos de realce). Sem GPUI.
//!
//! Toda posição recebida é ajustada para o limite de caractere mais
//! próximo à esquerda, então nenhum método entra em pânico com um byte no
//! meio de um caractere.

use std::ops::Range;

use ropey::Rope;
use unicode_segmentation::UnicodeSegmentation;

/// Uma troca de texto, com posições antes e depois (linha, byte na linha):
/// o que a quebra de linha incremental e o tree-sitter precisam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Change {
    /// Byte onde começa.
    pub start: usize,
    /// Fim do trecho que saiu (no texto de antes).
    pub old_end: usize,
    /// Fim do trecho que entrou (no texto de depois).
    pub new_end: usize,
    /// `start` em (linha, byte na linha).
    pub start_pos: (usize, usize),
    /// `old_end` em (linha, byte na linha), no texto de antes.
    pub old_end_pos: (usize, usize),
    /// `new_end` em (linha, byte na linha), no texto de depois.
    pub new_end_pos: (usize, usize),
}

/// O texto, em rope (inserir e apagar no meio de texto grande é barato).
#[derive(Debug, Clone, Default)]
pub struct Buffer {
    rope: Rope,
}

impl Buffer {
    /// Buffer com `text`.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
        }
    }

    /// Tamanho em bytes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rope.len_bytes()
    }

    /// Vazio?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rope.len_bytes() == 0
    }

    /// O texto inteiro.
    #[must_use]
    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Um trecho (ajustado aos limites de caractere).
    #[must_use]
    pub fn slice(&self, range: Range<usize>) -> String {
        let (start, end) = (self.char_at(range.start), self.char_at(range.end));
        self.rope.slice(start..end.max(start)).to_string()
    }

    /// Troca `range` por `text`; devolve o intervalo ajustado que saiu.
    pub fn replace(&mut self, range: Range<usize>, text: &str) -> Range<usize> {
        let c = self.replace_tracked(range, text);
        c.start..c.old_end
    }

    /// Como [`Self::replace`], devolvendo a troca com as posições.
    pub fn replace_tracked(&mut self, range: Range<usize>, text: &str) -> Change {
        let start = self.clamp(range.start);
        let end = self.clamp(range.end).max(start);
        let (start_pos, old_end_pos) = (self.point(start), self.point(end));
        let (cs, ce) = (self.rope.byte_to_char(start), self.rope.byte_to_char(end));
        self.rope.remove(cs..ce);
        self.rope.insert(cs, text);
        let new_end = start + text.len();
        Change {
            start,
            old_end: end,
            new_end,
            start_pos,
            old_end_pos,
            new_end_pos: self.point(new_end),
        }
    }

    /// `offset` em (linha, byte na linha).
    #[must_use]
    pub fn point(&self, offset: usize) -> (usize, usize) {
        let offset = self.clamp(offset);
        let line = self.rope.byte_to_line(offset);
        (line, offset - self.rope.line_to_byte(line))
    }

    /// Byte onde começa a linha `line` (o fim do texto, se passar).
    #[must_use]
    pub fn line_start(&self, line: usize) -> usize {
        if line >= self.line_count() {
            return self.len();
        }
        self.rope.line_to_byte(line)
    }

    /// Pedaços do trecho `range` como bytes, sem copiar a rope inteira
    /// (o tree-sitter lê assim).
    pub fn chunks_in(&self, range: Range<usize>) -> impl Iterator<Item = &[u8]> {
        let start = range.start.min(self.len());
        let end = range.end.clamp(start, self.len());
        self.rope.byte_slice(start..end).chunks().map(str::as_bytes)
    }

    /// O pedaço da rope que contém `offset`, a partir dele (para o
    /// tree-sitter ler sem copiar o texto).
    #[must_use]
    pub fn chunk_from(&self, offset: usize) -> &[u8] {
        if offset >= self.len() {
            return &[];
        }
        let (chunk, start, _, _) = self.rope.chunk_at_byte(offset);
        &chunk.as_bytes()[offset - start..]
    }

    /// A linha termina com `\r\n`? (vale a primeira linha com quebra).
    #[must_use]
    pub fn crlf(&self) -> bool {
        self.line_count() > 1 && {
            let end = self.line_range(0).end;
            self.rope.byte_slice(end..(end + 1).min(self.len())) == "\r"
        }
    }

    /// Ajusta `offset` para dentro do texto e para um limite de caractere.
    #[must_use]
    pub fn clamp(&self, offset: usize) -> usize {
        let c = self.char_at(offset);
        self.rope.char_to_byte(c)
    }

    fn char_at(&self, offset: usize) -> usize {
        self.rope.byte_to_char(offset.min(self.len()))
    }

    /// Número de linhas lógicas (texto vazio = 1; `\n` final abre uma).
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    /// Linha lógica que contém `offset`.
    #[must_use]
    pub fn line_of(&self, offset: usize) -> usize {
        self.rope.byte_to_line(self.clamp(offset))
    }

    /// Bytes da linha `line`, sem o `\n` (nem `\r\n`) do fim.
    #[must_use]
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let line = line.min(self.line_count().saturating_sub(1));
        let start = self.rope.line_to_byte(line);
        let next = self.rope.line_to_byte(line + 1);
        let slice = self.rope.line(line);
        let mut end = next;
        let n = slice.len_chars();
        if n > 0 && slice.char(n - 1) == '\n' {
            end -= 1;
            if n > 1 && slice.char(n - 2) == '\r' {
                end -= 1;
            }
        }
        start..end.max(start)
    }

    /// Texto da linha `line`, sem a quebra.
    #[must_use]
    pub fn line(&self, line: usize) -> String {
        self.slice(self.line_range(line))
    }

    /// Começo do grafema anterior a `offset` (o `\n` conta como um).
    #[must_use]
    pub fn prev_grapheme(&self, offset: usize) -> usize {
        let offset = self.clamp(offset);
        let line = self.line_range(self.line_of(offset));
        if offset <= line.start {
            // Começo da linha: volta para antes da quebra inteira (`\r\n`).
            let n = self.line_of(offset);
            return if n == 0 {
                0
            } else {
                self.line_range(n - 1).end
            };
        }
        let text = self.slice(line.start..offset);
        let last = text
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        line.start + last
    }

    /// Começo do grafema seguinte a `offset`.
    #[must_use]
    pub fn next_grapheme(&self, offset: usize) -> usize {
        let offset = self.clamp(offset);
        let line = self.line_range(self.line_of(offset));
        if offset >= line.end {
            let next = self.line_range(self.line_of(offset) + 1).start;
            return if next > offset { next } else { self.len() };
        }
        let text = self.slice(offset..line.end);
        let first = text.graphemes(true).next().map_or(0, str::len);
        offset + first
    }

    /// Começo da palavra à esquerda de `offset` (pula espaços antes).
    #[must_use]
    pub fn prev_word(&self, offset: usize) -> usize {
        let offset = self.clamp(offset);
        let line = self.line_range(self.line_of(offset));
        if offset <= line.start {
            return self.prev_grapheme(offset);
        }
        let text = self.slice(line.start..offset);
        let start = text
            .split_word_bound_indices()
            .rev()
            .find(|(_, w)| !w.trim().is_empty())
            .map_or(0, |(i, _)| i);
        line.start + start
    }

    /// Fim da palavra à direita de `offset` (pula espaços antes).
    #[must_use]
    pub fn next_word(&self, offset: usize) -> usize {
        let offset = self.clamp(offset);
        let line = self.line_range(self.line_of(offset));
        if offset >= line.end {
            return self.next_grapheme(offset);
        }
        let text = self.slice(offset..line.end);
        let end = text
            .split_word_bound_indices()
            .find(|(_, w)| !w.trim().is_empty())
            .map_or(text.len(), |(i, w)| i + w.len());
        offset + end
    }

    /// A palavra (ou o trecho de espaços/pontuação) em `offset`.
    #[must_use]
    pub fn word_at(&self, offset: usize) -> Range<usize> {
        let offset = self.clamp(offset);
        let line = self.line_range(self.line_of(offset));
        let text = self.slice(line.clone());
        let rel = offset - line.start;
        text.split_word_bound_indices()
            .find(|(i, w)| rel >= *i && rel < i + w.len())
            .map_or(offset..offset, |(i, w)| {
                line.start + i..line.start + i + w.len()
            })
    }

    /// Posição UTF-8 → UTF-16 (o IME conta em UTF-16).
    #[must_use]
    pub fn utf16_of(&self, offset: usize) -> usize {
        self.rope.char_to_utf16_cu(self.char_at(offset))
    }

    /// Posição UTF-16 → UTF-8.
    #[must_use]
    pub fn offset_of_utf16(&self, offset: usize) -> usize {
        let cu = offset.min(self.rope.len_utf16_cu());
        self.rope.char_to_byte(self.rope.utf16_cu_to_char(cu))
    }

    /// Tamanho em unidades UTF-16.
    #[must_use]
    pub fn len_utf16(&self) -> usize {
        self.rope.len_utf16_cu()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linhas_sem_quebra_e_com_crlf() {
        let b = Buffer::new("um\r\ndois\n\n");
        assert_eq!(b.line_count(), 4);
        assert_eq!(b.line(0), "um");
        assert_eq!(b.line(1), "dois");
        assert_eq!(b.line(2), "");
        assert_eq!(b.line_range(3), 10..10);
        assert_eq!(b.line_of(5), 1);
        assert_eq!(b.prev_grapheme(4), 2, "\\r\\n volta inteiro");
        assert_eq!(b.next_grapheme(2), 4);
        assert_eq!(Buffer::new("a\rb").line_count(), 1, "\\r solto não quebra");
    }

    #[test]
    fn grafemas_e_utf8() {
        let b = Buffer::new("aé👍🏽\nb");
        assert_eq!(b.next_grapheme(0), 1);
        assert_eq!(b.next_grapheme(1), 3);
        assert_eq!(b.next_grapheme(3), 11, "emoji com tom é um grafema");
        assert_eq!(b.next_grapheme(11), 12, "o \\n é um passo");
        assert_eq!(b.prev_grapheme(11), 3);
        assert_eq!(b.prev_grapheme(12), 11);
        assert_eq!(b.clamp(2), 1, "byte no meio do é volta ao começo");
        assert_eq!(b.slice(2..5), "é");
    }

    #[test]
    fn palavras() {
        let b = Buffer::new("foo  bar,baz");
        assert_eq!(b.next_word(0), 3);
        assert_eq!(b.next_word(3), 8);
        assert_eq!(b.prev_word(12), 9);
        assert_eq!(b.prev_word(5), 0);
        assert_eq!(b.word_at(1), 0..3);
    }

    #[test]
    fn utf16_ida_e_volta() {
        let b = Buffer::new("a😀b");
        assert_eq!(b.utf16_of(5), 3);
        assert_eq!(b.offset_of_utf16(3), 5);
        assert_eq!(b.len_utf16(), 4);
    }

    #[test]
    fn replace_ajusta_limites() {
        let mut b = Buffer::new("café");
        let gone = b.replace(4..99, "e!");
        assert_eq!(gone, 3..5);
        assert_eq!(b.text(), "cafe!");
    }
}
