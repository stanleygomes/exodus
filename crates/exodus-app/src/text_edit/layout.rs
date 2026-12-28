//! Quebra de linha visual, sem GPUI: cada linha lógica vira uma ou mais
//! linhas na tela ("rows") que cabem na largura. Quebra depois de espaço
//! quando dá; palavra maior que a largura quebra no meio.
//!
//! **Incremental por linha:** guarda onde cada linha lógica quebra (em
//! bytes relativos ao começo dela) e, a cada mudança, só refaz as linhas
//! que as trocas do diário do modelo ([`Change`]) tocaram; as outras não
//! são lidas nem medidas. Largura nova refaz tudo. Sem quebra (o padrão do
//! editor de código), uma linha lógica = uma linha da tela e nada é
//! guardado nem medido.
//!
//! A largura vem de fora ([`Measure`]: a vista mede com a fonte; os
//! testes usam larguras fixas). Fonte mono: caractere a caractere, num
//! cache, e linha ASCII nem consulta o cache. Fonte proporcional (campos
//! da UI): cada linha lógica é moldada inteira pela fonte real (kerning) e
//! o x de cada caractere fica em [`LineXs`], incremental como a quebra.

use std::collections::HashMap;
use std::ops::Range;

use super::buffer::{Buffer, Change};
use super::measure::{LineXs, Measure, splice};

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
struct CharWidths {
    map: HashMap<char, f32>,
    fallback: f32,
    /// Fonte mono: todo ASCII tem esta largura.
    ascii: Option<f32>,
}

impl CharWidths {
    fn width(&mut self, c: char, measure: &mut dyn Measure) -> f32 {
        if c.is_ascii()
            && let Some(w) = self.ascii
        {
            return w;
        }
        *self.map.entry(c).or_insert_with(|| measure.char_width(c))
    }

    fn known(&self, c: char) -> f32 {
        match self.ascii {
            Some(w) if c.is_ascii() => w,
            _ => self.map.get(&c).copied().unwrap_or(self.fallback),
        }
    }
}

/// As linhas da tela para uma largura (ou sem quebra).
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// Por linha lógica, onde começam as linhas da tela depois da
    /// primeira (bytes relativos); `None` = a refazer. Vazio sem quebra.
    breaks: Vec<Option<Vec<u32>>>,
    /// Primeira linha da tela de cada linha lógica (+ o total no fim).
    first_row: Vec<usize>,
    widths: CharWidths,
    /// X por caractere de cada linha (só fonte proporcional).
    xs: LineXs,
    /// Largura da quebra; `None` = sem quebra.
    width: Option<f32>,
    /// Linhas lógicas (sem quebra, é tudo que se guarda).
    lines: usize,
    version: Option<u64>,
    rewrapped: usize,
}

impl Layout {
    /// Põe em dia com o texto (`version` e o diário `changes`) e a largura
    /// (`None` = sem quebra); `true` se mudou algo.
    pub fn update(
        &mut self,
        buffer: &Buffer,
        version: u64,
        changes: &[Change],
        width: Option<f32>,
        measure: &mut dyn Measure,
    ) -> bool {
        let same_width = match (self.width, width) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 0.5,
            _ => false,
        };
        if self.version == Some(version) && same_width {
            return false;
        }
        let full = !same_width || self.version.is_none() || changes.is_empty();
        if full {
            self.widths.fallback = measure.char_width('0');
            let (i, m) = (measure.char_width('i'), measure.char_width('M'));
            self.widths.ascii = ((i - m).abs() < 0.01).then_some(i);
        }
        self.width = width;
        self.version = Some(version);
        self.lines = buffer.line_count();
        self.rewrapped = 0;
        if self.widths.ascii.is_none() {
            let line = |i: usize| buffer.line(i);
            self.xs.update(self.lines, changes, full, &line, measure);
        } else {
            self.xs.clear();
        }
        let Some(width) = width else {
            self.breaks.clear();
            self.first_row.clear();
            return true;
        };
        if full {
            self.breaks = vec![None; self.lines];
        } else {
            self.splice(changes);
        }
        if self.breaks.len() != self.lines {
            self.breaks = vec![None; self.lines];
        }
        self.rewrap(buffer, width, measure);
        true
    }

    /// Linhas que a última atualização refez (para teste e medida).
    #[must_use]
    pub const fn rewrapped(&self) -> usize {
        self.rewrapped
    }

    /// Com quebra de linha?
    #[must_use]
    pub const fn wraps(&self) -> bool {
        self.width.is_some()
    }

    /// Linhas que a última atualização moldou (fonte proporcional).
    #[must_use]
    pub const fn shaped(&self) -> usize {
        self.xs.shaped()
    }

    fn splice(&mut self, changes: &[Change]) {
        splice(&mut self.breaks, changes);
    }

    fn rewrap(&mut self, buffer: &Buffer, width: f32, measure: &mut dyn Measure) {
        for line in 0..self.breaks.len() {
            if self.breaks[line].is_none() {
                let text = buffer.line(line);
                let mut w = |k: usize, c: char| match self.xs.width(line, k) {
                    Some(w) => w,
                    None => self.widths.width(c, measure),
                };
                self.breaks[line] = Some(wrap_line(&text, width, &mut w));
                self.rewrapped += 1;
            }
        }
        self.first_row.clear();
        self.first_row.reserve(self.breaks.len() + 1);
        let mut acc = 0;
        for b in &self.breaks {
            self.first_row.push(acc);
            acc += 1 + b.as_ref().map_or(0, Vec::len);
        }
        self.first_row.push(acc);
    }

    /// Largura de `c` na fonte (a medida guardada).
    #[must_use]
    pub fn char_width(&self, c: char) -> f32 {
        self.widths.known(c)
    }

    /// Quantas linhas da tela.
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.first_row.last().copied().unwrap_or(self.lines).max(1)
    }

    /// A linha da tela `row`, se existir.
    #[must_use]
    pub fn row(&self, buffer: &Buffer, row: usize) -> Option<Row> {
        if row >= self.row_count() {
            return None;
        }
        let line = self.line_of_row(row);
        let r = buffer.line_range(line);
        let Some(Some(breaks)) = self.breaks.get(line) else {
            return Some(Row { line, range: r });
        };
        let sub = row - self.first_row[line];
        let at = |i: usize| match i {
            0 => r.start,
            i => breaks.get(i - 1).map_or(r.end, |b| r.start + *b as usize),
        };
        let end = if sub < breaks.len() {
            at(sub + 1)
        } else {
            r.end
        };
        Some(Row {
            line,
            range: at(sub)..end,
        })
    }

    /// Linha lógica da linha da tela `row`.
    #[must_use]
    pub fn line_of_row(&self, row: usize) -> usize {
        if self.first_row.is_empty() {
            return row.min(self.lines.saturating_sub(1));
        }
        self.first_row
            .partition_point(|f| *f <= row)
            .saturating_sub(1)
            .min(self.breaks.len().saturating_sub(1))
    }

    /// Primeira linha da tela da linha lógica `line`.
    #[must_use]
    pub fn first_row_of(&self, line: usize) -> usize {
        self.first_row.get(line).copied().unwrap_or(line)
    }

    /// Linha da tela do cursor em `offset` (na quebra, a de baixo).
    #[must_use]
    pub fn row_of(&self, buffer: &Buffer, offset: usize) -> usize {
        let line = buffer.line_of(offset);
        let Some(Some(breaks)) = self.breaks.get(line) else {
            return line;
        };
        let rel = buffer.clamp(offset) - buffer.line_start(line);
        self.first_row_of(line) + breaks.partition_point(|b| *b as usize <= rel)
    }

    /// X do cursor em `offset` (relativo ao começo da linha da tela).
    #[must_use]
    pub fn x_of(&self, buffer: &Buffer, offset: usize) -> f32 {
        self.x_in_row(buffer, self.row_of(buffer, offset), offset)
    }

    /// X de `offset` a partir do começo da linha da tela `row` (limitado a
    /// ela: no fim de uma linha quebrada, `x_of` daria a de baixo).
    #[must_use]
    pub fn x_in_row(&self, buffer: &Buffer, row: usize, offset: usize) -> f32 {
        let Some(row) = self.row(buffer, row) else {
            return 0.0;
        };
        let end = offset.clamp(row.range.start, row.range.end);
        let base = self.char_base(buffer, &row);
        buffer
            .slice(row.range.start..end)
            .chars()
            .enumerate()
            .map(|(j, c)| self.known(row.line, base + j, c))
            .sum()
    }

    /// Largura do caractere `c`, o `k`-ésimo da linha lógica `line`.
    fn known(&self, line: usize, k: usize, c: char) -> f32 {
        self.xs
            .width(line, k)
            .unwrap_or_else(|| self.widths.known(c))
    }

    /// Quantos caracteres da linha lógica vêm antes da linha da tela `row`
    /// (só conta com fonte proporcional; na mono não é usado).
    fn char_base(&self, buffer: &Buffer, row: &Row) -> usize {
        if !self.xs.has(row.line) {
            return 0;
        }
        let start = buffer.line_start(row.line);
        buffer.slice(start..row.range.start).chars().count()
    }

    /// Posição mais próxima de `x` na linha da tela `row`.
    #[must_use]
    pub fn offset_at(&self, buffer: &Buffer, row: usize, x: f32) -> usize {
        let row = row.min(self.row_count() - 1);
        let Some(r) = self.row(buffer, row) else {
            return 0;
        };
        let text = buffer.slice(r.range.clone());
        let base = self.char_base(buffer, &r);
        let mut acc = 0.0;
        for (j, (i, c)) in text.char_indices().enumerate() {
            let w = self.known(r.line, base + j, c);
            if x < acc + w / 2.0 {
                return r.range.start + i;
            }
            acc += w;
        }
        // Linha quebrada: o fim dela é o começo da próxima, então fica
        // antes do último caractere para não pular de linha.
        let wrapped = self
            .row(buffer, row + 1)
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
        let row = self.row_of(buffer, offset);
        if delta < 0 && row == 0 {
            return 0;
        }
        let target = row.saturating_add_signed(delta);
        if target >= self.row_count() {
            return buffer.len();
        }
        self.offset_at(buffer, target, goal_x)
    }

    /// Começo e fim da linha da tela de `offset` (Home/End).
    #[must_use]
    pub fn row_bounds(&self, buffer: &Buffer, offset: usize) -> Range<usize> {
        let row = self.row_of(buffer, offset);
        let Some(r) = self.row(buffer, row) else {
            return 0..0;
        };
        let end = self.offset_at(buffer, row, f32::INFINITY);
        r.range.start..end
    }
}

/// Onde a linha `text` quebra (bytes relativos), na largura `width`;
/// `char_width(k, c)` = largura do `k`-ésimo caractere.
fn wrap_line(text: &str, width: f32, char_width: &mut dyn FnMut(usize, char) -> f32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut x = 0.0;
    // Depois do último espaço da linha da tela atual (onde quebrar).
    let mut brk: Option<(usize, f32)> = None;
    for (k, (i, c)) in text.char_indices().enumerate() {
        let w = char_width(k, c);
        // Espaço que estoura fica pendurado no fim (não abre linha).
        if x + w > width && i > start && !c.is_whitespace() {
            let (at, consumed) = match brk {
                Some((b, bx)) if b > start => (b, bx),
                _ => (i, x),
            };
            out.push(u32::try_from(at).unwrap_or(u32::MAX));
            start = at;
            x -= consumed;
            brk = None;
        }
        x += w;
        if c.is_whitespace() {
            brk = Some((i + c.len_utf8(), x));
        }
    }
    out
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
