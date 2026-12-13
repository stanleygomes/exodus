//! Quebra de linha visual, sem GPUI: cada linha lógica vira uma ou mais
//! linhas na tela ("rows") que cabem na largura. Quebra depois de espaço
//! quando dá; palavra maior que a largura quebra no meio.
//!
//! A largura de cada caractere vem de fora (a vista mede com a fonte; os
//! testes usam larguras fixas) e fica num cache, usado depois para
//! posicionar o cursor e achar o caractere sob o mouse.
//!
//! Limite conhecido: refaz o texto todo a cada mudança (O(n)). Para notas
//! é folgado; o editor do M12 pode refazer só as linhas sujas.

use std::collections::HashMap;
use std::ops::Range;

use super::buffer::Buffer;

/// Uma linha na tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Linha lógica de onde vem.
    pub line: usize,
    /// Bytes (no texto todo) desta linha da tela.
    pub range: Range<usize>,
}

/// Larguras por caractere, medidas uma vez.
#[derive(Debug, Clone, Default)]
pub struct CharWidths {
    map: HashMap<char, f32>,
    fallback: f32,
}

impl CharWidths {
    fn width(&mut self, c: char, measure: &mut dyn FnMut(char) -> f32) -> f32 {
        *self.map.entry(c).or_insert_with(|| measure(c))
    }

    fn known(&self, c: char) -> f32 {
        self.map.get(&c).copied().unwrap_or(self.fallback)
    }
}

/// As linhas da tela para uma largura.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    rows: Vec<Row>,
    widths: CharWidths,
    width: f32,
    version: Option<u64>,
}

impl Layout {
    /// Refaz se o texto (`version`) ou a largura mudaram; `true` se refez.
    pub fn update(
        &mut self,
        buffer: &Buffer,
        version: u64,
        width: f32,
        measure: &mut dyn FnMut(char) -> f32,
    ) -> bool {
        if self.version == Some(version) && (self.width - width).abs() < 0.5 {
            return false;
        }
        self.widths.fallback = measure('0');
        self.width = width;
        self.version = Some(version);
        self.rows.clear();
        for line in 0..buffer.line_count() {
            let range = buffer.line_range(line);
            let text = buffer.slice(range.clone());
            self.wrap_line(line, range.start, &text, measure);
        }
        true
    }

    fn wrap_line(
        &mut self,
        line: usize,
        base: usize,
        text: &str,
        measure: &mut dyn FnMut(char) -> f32,
    ) {
        let mut start = 0;
        let mut x = 0.0;
        // Depois do último espaço da linha da tela atual (onde quebrar).
        let mut brk: Option<(usize, f32)> = None;
        for (i, c) in text.char_indices() {
            let w = self.widths.width(c, measure);
            // Espaço que estoura fica pendurado no fim (não abre linha).
            if x + w > self.width && i > start && !c.is_whitespace() {
                let (at, consumed) = match brk {
                    Some((b, bx)) if b > start => (b, bx),
                    _ => (i, x),
                };
                self.rows.push(Row {
                    line,
                    range: base + start..base + at,
                });
                start = at;
                x -= consumed;
                brk = None;
            }
            x += w;
            if c.is_whitespace() {
                brk = Some((i + c.len_utf8(), x));
            }
        }
        self.rows.push(Row {
            line,
            range: base + start..base + text.len(),
        });
    }

    /// As linhas da tela.
    #[must_use]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// Linha da tela do cursor em `offset` (na quebra, a de baixo).
    #[must_use]
    pub fn row_of(&self, offset: usize) -> usize {
        let after = self.rows.partition_point(|r| r.range.start <= offset);
        after.saturating_sub(1)
    }

    /// X do cursor em `offset` (relativo ao começo da linha da tela).
    #[must_use]
    pub fn x_of(&self, buffer: &Buffer, offset: usize) -> f32 {
        self.x_in_row(buffer, self.row_of(offset), offset)
    }

    /// X de `offset` medido a partir do começo da linha da tela `row`
    /// (limitado a ela: no fim de uma linha quebrada, `x_of` daria a de
    /// baixo).
    #[must_use]
    pub fn x_in_row(&self, buffer: &Buffer, row: usize, offset: usize) -> f32 {
        let Some(row) = self.rows.get(row) else {
            return 0.0;
        };
        let end = offset.clamp(row.range.start, row.range.end);
        buffer
            .slice(row.range.start..end)
            .chars()
            .map(|c| self.widths.known(c))
            .sum()
    }

    /// Posição mais próxima de `x` na linha da tela `row`.
    #[must_use]
    pub fn offset_at(&self, buffer: &Buffer, row: usize, x: f32) -> usize {
        let Some(r) = self.rows.get(row.min(self.rows.len().saturating_sub(1))) else {
            return 0;
        };
        let text = buffer.slice(r.range.clone());
        let mut acc = 0.0;
        for (i, c) in text.char_indices() {
            let w = self.widths.known(c);
            if x < acc + w / 2.0 {
                return r.range.start + i;
            }
            acc += w;
        }
        // Linha quebrada: o fim dela é o começo da próxima, então fica
        // antes do último caractere para não pular de linha.
        let wrapped = self
            .rows
            .get(row + 1)
            .is_some_and(|n| n.line == r.line && r.range.end > r.range.start);
        if wrapped {
            buffer.prev_grapheme(r.range.end)
        } else {
            r.range.end
        }
    }

    /// Uma linha da tela acima/abaixo (`delta`), mirando `goal_x`.
    #[must_use]
    pub fn vertical(&self, buffer: &Buffer, offset: usize, delta: isize, goal_x: f32) -> usize {
        let row = self.row_of(offset);
        let target = row.saturating_add_signed(delta);
        if delta < 0 && row == 0 {
            return 0;
        }
        if target >= self.rows.len() {
            return buffer.len();
        }
        self.offset_at(buffer, target, goal_x)
    }

    /// Começo e fim da linha da tela de `offset` (Home/End).
    #[must_use]
    pub fn row_bounds(&self, buffer: &Buffer, offset: usize) -> Range<usize> {
        let row = self.row_of(offset);
        let Some(r) = self.rows.get(row) else {
            return 0..0;
        };
        let end = self.offset_at(buffer, row, f32::INFINITY);
        r.range.start..end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada caractere 1, os largos (CJK) 2.
    fn mono(c: char) -> f32 {
        if c > '\u{2E80}' { 2.0 } else { 1.0 }
    }

    fn layout(text: &str, width: f32) -> (Buffer, Layout) {
        let b = Buffer::new(text);
        let mut l = Layout::default();
        l.update(&b, 0, width, &mut mono);
        (b, l)
    }

    fn texts(b: &Buffer, l: &Layout) -> Vec<String> {
        l.rows().iter().map(|r| b.slice(r.range.clone())).collect()
    }

    #[test]
    fn quebra_depois_do_espaco() {
        let (b, l) = layout("um dois tres quatro", 9.0);
        assert_eq!(texts(&b, &l), ["um dois ", "tres ", "quatro"]);
    }

    #[test]
    fn palavra_maior_que_a_largura_quebra_no_meio() {
        let (b, l) = layout("abcdefghij", 4.0);
        assert_eq!(texts(&b, &l), ["abcd", "efgh", "ij"]);
    }

    #[test]
    fn largos_e_linhas_vazias() {
        let (b, l) = layout("日本語です\n\nx", 5.0);
        assert_eq!(texts(&b, &l), ["日本", "語で", "す", "", "x"]);
        assert_eq!(l.rows()[3].line, 1);
    }

    #[test]
    fn cursor_na_quebra_fica_embaixo_e_no_fim_da_linha_fica_nela() {
        let (b, l) = layout("abcd efgh\nij", 5.0);
        assert_eq!(texts(&b, &l), ["abcd ", "efgh", "ij"]);
        assert_eq!(l.row_of(5), 1);
        assert_eq!(l.row_of(9), 1, "fim da linha lógica");
        assert_eq!(l.row_of(10), 2);
        assert!((l.x_of(&b, 7) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn subir_descer_e_home_end_visuais() {
        let (b, l) = layout("abcd efgh\nij", 5.0);
        assert_eq!(l.vertical(&b, 2, 1, 2.0), 7);
        assert_eq!(l.vertical(&b, 7, 1, 2.0), 12);
        assert_eq!(l.vertical(&b, 2, -1, 2.0), 0);
        assert_eq!(l.vertical(&b, 11, 1, 1.0), b.len());
        assert_eq!(l.row_bounds(&b, 1), 0..4, "End na quebra fica antes dela");
        assert_eq!(l.row_bounds(&b, 6), 5..9);
    }

    #[test]
    fn so_refaz_quando_muda() {
        let (b, mut l) = layout("abc", 10.0);
        assert!(!l.update(&b, 0, 10.0, &mut mono));
        assert!(l.update(&b, 0, 2.0, &mut mono));
        assert!(l.update(&b, 1, 2.0, &mut mono));
    }
}
