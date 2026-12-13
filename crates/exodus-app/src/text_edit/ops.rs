//! Operações de editor de código sobre o [`TextModel`], sem GPUI: comentar
//! linha, mover e duplicar linhas, recuo (Tab/Shift+Tab e o automático do
//! Enter), próxima ocorrência (Ctrl+D) e ir para linha. Tudo vale para
//! cada seleção e entra no desfazer como um passo só.

use std::ops::Range;

use super::model::{After, Selection, TextModel};
use super::search;

/// Como a linguagem comenta uma linha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentStyle {
    /// `// texto`
    Line(&'static str),
    /// `<!-- texto -->`
    Block(&'static str, &'static str),
}

/// Troca + onde fica o cursor, relativo ao começo do que entrou.
type Placed = (Range<usize>, String, usize);

impl TextModel {
    /// Blocos de linhas (inclusivos) cobertos pelas seleções, juntando
    /// os vizinhos. Seleção que termina no começo de uma linha não a pega.
    #[must_use]
    pub fn line_blocks(&self) -> Vec<(usize, usize)> {
        let b = &self.buffer;
        let mut out: Vec<(usize, usize)> = Vec::new();
        for s in &self.sels {
            let r = s.range();
            let first = b.line_of(r.start);
            let mut last = b.line_of(r.end);
            if last > first && r.end == b.line_start(last) {
                last -= 1;
            }
            match out.last_mut() {
                Some(prev) if first <= prev.1 + 1 => prev.1 = prev.1.max(last),
                _ => out.push((first, last)),
            }
        }
        out
    }

    pub(super) fn newline_text(&self) -> &'static str {
        if self.buffer.crlf() { "\r\n" } else { "\n" }
    }

    fn lines_text(&self, first: usize, last: usize) -> String {
        let nl = self.newline_text();
        (first..=last)
            .map(|l| self.buffer.line(l))
            .collect::<Vec<_>>()
            .join(nl)
    }

    /// Comenta ou descomenta as linhas das seleções (Ctrl+/): se todas as
    /// linhas com texto já estão comentadas, tira; senão, põe.
    pub fn toggle_comment(&mut self, style: CommentStyle) {
        let lines: Vec<usize> = self
            .line_blocks()
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .filter(|l| !self.buffer.line(*l).trim().is_empty())
            .collect();
        let (open, close) = match style {
            CommentStyle::Line(t) => (t, ""),
            CommentStyle::Block(o, c) => (o, c),
        };
        let commented = |l: &usize| {
            let text = self.buffer.line(*l);
            let t = text.trim();
            t.starts_with(open) && t.ends_with(close)
        };
        let edits = if !lines.is_empty() && lines.iter().all(commented) {
            lines
                .iter()
                .flat_map(|l| self.uncomment_line(*l, open, close))
                .collect()
        } else {
            let indent = lines.iter().map(|l| self.indent_of(*l).len()).min();
            let col = indent.unwrap_or(0);
            lines
                .iter()
                .flat_map(|l| self.comment_line(*l, col, open, close))
                .collect()
        };
        self.transact(edits, After::Follow);
    }

    fn comment_line(
        &self,
        line: usize,
        col: usize,
        open: &str,
        close: &str,
    ) -> Vec<(Range<usize>, String)> {
        let r = self.buffer.line_range(line);
        let at = r.start + col;
        let mut out = vec![(at..at, format!("{open} "))];
        if !close.is_empty() {
            out.push((r.end..r.end, format!(" {close}")));
        }
        out
    }

    fn uncomment_line(&self, line: usize, open: &str, close: &str) -> Vec<(Range<usize>, String)> {
        let r = self.buffer.line_range(line);
        let text = self.buffer.line(line);
        let start = r.start + (text.len() - text.trim_start().len());
        let mut cut = open.len();
        if text[start - r.start + cut..].starts_with(' ') {
            cut += 1;
        }
        let mut out = vec![(start..start + cut, String::new())];
        if !close.is_empty() {
            let end = r.start + text.trim_end().len();
            // `<!--->` e `/*/`: o fecho divide letras com a abertura.
            let mut from = (end - close.len()).max(start + cut);
            if from > start + cut && text[..from - r.start].ends_with(' ') {
                from -= 1;
            }
            out.push((from..end, String::new()));
        }
        out
    }

    /// Recuo (espaços e tabs) do começo da linha.
    #[must_use]
    pub fn indent_of(&self, line: usize) -> String {
        let text = self.buffer.line(line);
        let n = text.len() - text.trim_start_matches([' ', '\t']).len();
        text[..n].to_owned()
    }

    /// Move as linhas das seleções uma linha para cima ou para baixo
    /// (Alt+↑/↓). No limite do texto, nada.
    pub fn move_lines(&mut self, up: bool) {
        let blocks = self.line_blocks();
        let last_line = self.buffer.line_count() - 1;
        let stuck = blocks.first().is_some_and(|b| up && b.0 == 0)
            || blocks.last().is_some_and(|b| !up && b.1 == last_line);
        if blocks.is_empty() || stuck {
            return;
        }
        let nl = self.newline_text();
        let mut edits = Vec::new();
        let mut shifts = Vec::new();
        for &(a, b) in &blocks {
            let block = self.lines_text(a, b);
            let (range, text, delta) = if up {
                let other = self.buffer.line(a - 1);
                let range = self.buffer.line_start(a - 1)..self.buffer.line_range(b).end;
                let delta = -((other.len() + nl.len()) as isize);
                (range, format!("{block}{nl}{other}"), delta)
            } else {
                let other = self.buffer.line(b + 1);
                let range = self.buffer.line_start(a)..self.buffer.line_range(b + 1).end;
                let delta = (other.len() + nl.len()) as isize;
                (range, format!("{other}{nl}{block}"), delta)
            };
            edits.push((range, text));
            shifts.push((self.buffer.line_start(a), self.block_end(b), delta));
        }
        let sels = self.shifted(&shifts);
        self.transact(edits, After::Given(sels));
    }

    /// Fim do bloco que termina na linha `b` para deslocar seleções: o
    /// começo da linha seguinte (seleção de linhas inteiras termina lá).
    fn block_end(&self, b: usize) -> usize {
        if b + 1 < self.buffer.line_count() {
            self.buffer.line_start(b + 1)
        } else {
            self.buffer.line_range(b).end
        }
    }

    /// Seleções deslocadas: as que caem em `[start, end]` andam `delta`.
    fn shifted(&self, shifts: &[(usize, usize, isize)]) -> Vec<Selection> {
        let shift = |p: usize| {
            shifts
                .iter()
                .find(|(s, e, _)| (*s..=*e).contains(&p))
                .map_or(p, |(_, _, d)| p.saturating_add_signed(*d))
        };
        self.sels
            .iter()
            .map(|s| Selection {
                anchor: shift(s.anchor),
                head: shift(s.head),
            })
            .collect()
    }

    /// Duplica as linhas das seleções acima ou abaixo (Shift+Alt+↑/↓); o
    /// cursor vai para a cópia de baixo (↓) ou fica na de cima (↑).
    pub fn duplicate_lines(&mut self, up: bool) {
        let nl = self.newline_text();
        let mut edits = Vec::new();
        let mut shifts = Vec::new();
        // Cada cópia empurra as seleções dos blocos seguintes.
        let mut before = 0isize;
        for (a, b) in self.line_blocks() {
            let block = self.lines_text(a, b);
            let (start, end) = (self.buffer.line_start(a), self.buffer.line_range(b).end);
            let added = (block.len() + nl.len()) as isize;
            if up {
                edits.push((start..start, format!("{block}{nl}")));
                shifts.push((start, self.block_end(b), before));
            } else {
                edits.push((end..end, format!("{nl}{block}")));
                shifts.push((start, self.block_end(b), before + added));
            }
            before += added;
        }
        let sels = self.shifted(&shifts);
        self.transact(edits, After::Given(sels));
    }

    /// Tab: com seleção de várias linhas, recua as linhas; senão põe
    /// `unit` no lugar de cada seleção.
    pub fn indent(&mut self, unit: &str) {
        let multi = self.sels.iter().any(|s| {
            let r = s.range();
            self.buffer.line_of(r.start) != self.buffer.line_of(r.end)
        });
        if !multi {
            return self.insert(unit);
        }
        let edits = self
            .line_blocks()
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .filter(|l| !self.buffer.line(*l).is_empty())
            .map(|l| {
                let at = self.buffer.line_start(l);
                (at..at, unit.to_owned())
            })
            .collect();
        self.transact(edits, After::Follow);
    }

    /// Shift+Tab: tira um nível de recuo (um tab ou até `unit` espaços).
    pub fn outdent(&mut self, unit: &str) {
        let edits = self
            .line_blocks()
            .into_iter()
            .flat_map(|(a, b)| a..=b)
            .filter_map(|l| {
                let text = self.buffer.line(l);
                let n = if text.starts_with('\t') {
                    1
                } else {
                    text.len() - text.trim_start_matches(' ').len()
                };
                let n = n.min(unit.len().max(1));
                let at = self.buffer.line_start(l);
                (n > 0).then(|| (at..at + n, String::new()))
            })
            .collect();
        self.transact(edits, After::Follow);
    }

    /// Enter com recuo automático: copia o recuo da linha; depois de um
    /// dos `openers` (`{`, `(`, `:` do Python...) recua um nível a mais e,
    /// se o fechamento vem logo depois, ele desce para a própria linha.
    pub fn newline(&mut self, unit: &str, openers: &str) {
        let nl = self.newline_text();
        let placed: Vec<Placed> = self
            .sels
            .iter()
            .map(|s| {
                let r = s.range();
                let line = self.buffer.line_of(r.start);
                let start = self.buffer.line_start(line);
                let mut indent = self.indent_of(line);
                indent.truncate(r.start - start);
                let before = self.buffer.slice(start..r.start);
                let opener = before
                    .trim_end()
                    .chars()
                    .last()
                    .filter(|c| openers.contains(*c));
                let line_end = self.buffer.line_range(line).end;
                let next = self
                    .buffer
                    .slice(r.end..line_end)
                    .trim_start()
                    .chars()
                    .next();
                let mut text = format!("{nl}{indent}");
                if opener.is_some() {
                    text.push_str(unit);
                }
                let caret = text.len();
                if opener.zip(next).is_some_and(|(o, c)| closes(o, c)) {
                    text.push_str(&format!("{nl}{indent}"));
                }
                (r, text, caret)
            })
            .collect();
        self.history.seal();
        self.place(placed);
        self.history.seal();
    }

    /// Aplica trocas pondo cada cursor em `começo + caret` (já com o
    /// deslocamento das trocas anteriores).
    fn place(&mut self, mut placed: Vec<Placed>) {
        placed.sort_by_key(|(r, _, _)| r.start);
        let mut delta: isize = 0;
        let mut sels = Vec::with_capacity(placed.len());
        for (r, text, caret) in &placed {
            sels.push(Selection::caret(
                r.start.saturating_add_signed(delta) + caret,
            ));
            delta += text.len() as isize - r.len() as isize;
        }
        let edits = placed.into_iter().map(|(r, t, _)| (r, t)).collect();
        self.transact(edits, After::Given(sels));
    }

    /// Ctrl+D: sem seleção, seleciona a palavra do cursor; com seleção,
    /// acrescenta a próxima ocorrência do texto dela (dando a volta).
    /// `false` se não achou outra.
    pub fn select_next(&mut self) -> bool {
        let sel = self.selection();
        if sel.is_empty() {
            let w = self.buffer.word_at(sel.head);
            if w.is_empty() {
                return false;
            }
            let mut sels = self.sels.clone();
            sels[self.primary] = Selection {
                anchor: w.start,
                head: w.end,
            };
            self.set_selections(sels, self.primary);
            return true;
        }
        let needle = self.buffer.slice(sel.range());
        let from = self.sels.iter().map(|s| s.range().end).max().unwrap_or(0);
        let taken = |r: &Range<usize>| self.sels.iter().any(|s| s.range().start == r.start);
        let found = search::next_from(&self.buffer, &needle, true, from)
            .into_iter()
            .chain(search::next_from(&self.buffer, &needle, true, 0))
            .find(|r| !taken(r));
        match found {
            Some(r) => {
                self.add_selection(Selection {
                    anchor: r.start,
                    head: r.end,
                });
                true
            }
            None => false,
        }
    }

    /// Cursor na linha `line` (0 = a primeira), coluna `col` em
    /// caracteres (limitada à linha).
    pub fn goto_line(&mut self, line: usize, col: usize) {
        let line = line.min(self.buffer.line_count() - 1);
        let r = self.buffer.line_range(line);
        let text = self.buffer.slice(r.clone());
        let at = text
            .char_indices()
            .nth(col)
            .map_or(r.end, |(i, _)| r.start + i);
        self.select(Selection::caret(at));
    }
}

fn closes(open: char, close: char) -> bool {
    matches!((open, close), ('{', '}') | ('(', ')') | ('[', ']'))
}
