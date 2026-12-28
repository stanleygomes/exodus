//! Guias de recuo (linhas finas verticais em cada nível) e a moldura do
//! par do parêntese do cursor, só no modo código.

use std::ops::Range;

use gpui::{BorderStyle, Bounds, Pixels, outline, point, px, size};

use super::brackets::match_bracket;
use super::element::Prepared;
use super::indent::{Indent, of_buffer};
use super::view::TextEditor;

/// Até onde procurar a linha com texto mais perto de uma linha vazia.
const NEAR: usize = 100;
/// Quantas linhas em volta do cursor olhar atrás do par.
const BRACKET_LINES: usize = 400;

/// O nível de recuo de cada linha, em degraus de `step` caracteres de
/// recuo; linha vazia fica com o menor dos vizinhos com texto.
#[must_use]
pub fn levels(lines: &[Option<usize>], step: usize) -> Vec<usize> {
    let step = step.max(1);
    let near = |i: usize, dir: isize| -> usize {
        let mut j = i as isize + dir;
        for _ in 0..NEAR {
            let Some(l) = usize::try_from(j).ok().and_then(|j| lines.get(j)) else {
                return 0;
            };
            if let Some(n) = l {
                return *n;
            }
            j += dir;
        }
        0
    };
    (0..lines.len())
        .map(|i| match lines[i] {
            Some(n) => n / step,
            None => near(i, -1).min(near(i, 1)) / step,
        })
        .collect()
}

impl TextEditor {
    /// Degrau do recuo (em caracteres) e o caractere que recua; guardado
    /// por versão do texto.
    fn guide_step(&mut self) -> (usize, char) {
        let version = self.model.version();
        if let Some((v, step, c)) = self.guide_cache
            && v == version
        {
            return (step, c);
        }
        let (step, c) = match of_buffer(self.model.buffer()) {
            Some(Indent::Tabs) => (1, '\t'),
            Some(Indent::Spaces(n)) => (n, ' '),
            None if self.style.indent == "\t" => (1, '\t'),
            None => (self.style.indent.len().max(1), ' '),
        };
        self.guide_cache = Some((version, step, c));
        (step, c)
    }

    /// As guias das linhas da tela `rows`.
    pub(super) fn indent_guides(
        &mut self,
        out: &mut Prepared,
        rows: &Range<usize>,
        top: Pixels,
        left: Pixels,
    ) {
        let Some(code) = &self.style.code else {
            return;
        };
        let color = self.style.paint(code.guide);
        let (step, c) = self.guide_step();
        let unit = self.layout.char_width(c) * step as f32;
        let buf = self.model.buffer();
        let (first, last) = (
            self.layout.line_of_row(rows.start),
            self.layout.line_of_row(rows.end.saturating_sub(1)),
        );
        let from = first.saturating_sub(NEAR);
        let to = (last + NEAR + 1).min(buf.line_count());
        let indents: Vec<Option<usize>> = (from..to)
            .map(|i| {
                let l = buf.line(i);
                let t = l.trim_start_matches([' ', '\t']);
                (!t.is_empty()).then(|| l.len() - t.len())
            })
            .collect();
        let levels = levels(&indents, step);
        let lh = self.style.line_height;
        for row in rows.clone() {
            let line = self.layout.line_of_row(row);
            let level = levels.get(line - from).copied().unwrap_or(0);
            let y = top + px(row as f32 * lh);
            for j in 0..level {
                let x = left + px(j as f32 * unit);
                out.backgrounds.push(gpui::fill(
                    Bounds::new(point(x, y), size(px(1.0), px(lh))),
                    color,
                ));
            }
        }
    }

    /// A moldura nos dois lados do par do cursor.
    pub(super) fn bracket_frames(
        &self,
        out: &mut Prepared,
        rows: &Range<usize>,
        top: Pixels,
        left: Pixels,
    ) {
        let Some(code) = &self.style.code else {
            return;
        };
        let sel = self.model.selection();
        if !sel.is_empty() || self.model.selections().len() > 1 {
            return;
        }
        let buf = self.model.buffer();
        let line = buf.line_of(sel.head);
        let start = buf.line_start(line.saturating_sub(BRACKET_LINES));
        let end_line = (line + BRACKET_LINES).min(buf.line_count().saturating_sub(1));
        let end = buf.line_range(end_line).end;
        let text = buf.slice(start..end);
        let Some((a, b)) = match_bracket(&text, sel.head - start) else {
            return;
        };
        let lh = self.style.line_height;
        let color = self.style.paint(code.bracket);
        for at in [a + start, b + start] {
            let row = self.layout.row_of(buf, at);
            if !rows.contains(&row) {
                continue;
            }
            let x0 = self.layout.x_in_row(buf, row, at);
            let x1 = self.layout.x_in_row(buf, row, at + 1);
            let bounds = Bounds::new(
                point(left + px(x0), top + px(row as f32 * lh)),
                size(px((x1 - x0).max(1.0)), px(lh)),
            );
            out.backgrounds
                .push(outline(bounds, color, BorderStyle::Solid));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_vazia_herda_o_menor_vizinho() {
        let l = [Some(0), Some(4), None, Some(8), None, Some(4), Some(0)];
        assert_eq!(levels(&l, 4), [0, 1, 1, 2, 1, 1, 0]);
    }
}
