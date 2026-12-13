//! Margem do editor de código e os fundos de cada linha da tela: números
//! de linha (só na primeira linha da tela de cada linha lógica), marcas do
//! git, linha do cursor, ocorrências da busca, seleções e cursores.

use std::ops::Range;

use gpui::{Bounds, PaintQuad, Pixels, Point, SharedString, Window, fill, point, px, size};

use super::element::Prepared;
use super::highlight::SpanStyle;
use super::view::{LineMark, TextEditor};

/// Largura da faixa da marca do git.
const MARK_W: f32 = 3.0;

impl TextEditor {
    /// Largura da margem dos números (0 fora do modo código).
    pub(super) fn gutter_width(&self, window: &mut Window) -> f32 {
        if self.style.code.is_none() {
            return 0.0;
        }
        let digits = self.model.buffer().line_count().to_string().len().max(3);
        let ts = window.text_system().clone();
        let font_id = ts.resolve_font(&gpui::font(self.style.font_family.clone()));
        let w = ts
            .advance(font_id, px(self.style.font_size), '0')
            .map_or(self.style.font_size * 0.6, |s| f32::from(s.width));
        digits as f32 * w + 20.0
    }

    /// Números e marcas das linhas da tela `rows`.
    pub(super) fn paint_gutter(
        &self,
        out: &mut Prepared,
        rows: &Range<usize>,
        bounds: Bounds<Pixels>,
        top: Pixels,
        window: &mut Window,
    ) {
        let Some(code) = &self.style.code else {
            return;
        };
        let lh = self.style.line_height;
        let width = self.gutter_width(window);
        let buf = self.model.buffer();
        let current = buf.line_of(self.model.selection().head);
        let x0 = bounds.origin.x + px(self.style.padding);
        for row in rows.clone() {
            let line = self.layout.line_of_row(row);
            if self.layout.first_row_of(line) != row {
                continue;
            }
            let y = top + px(row as f32 * lh);
            if let Some(kind) = self.mark_of(line) {
                let color = match kind {
                    LineMark::Added => code.added,
                    LineMark::Modified => code.modified,
                    LineMark::Removed => code.removed,
                };
                let (dy, h) = match kind {
                    LineMark::Removed => (lh - 3.0, 4.0),
                    _ => (0.0, lh),
                };
                let at = point(x0 + px(width - 12.0), y + px(dy));
                out.gutter_quads.push(fill(
                    Bounds::new(at, size(px(MARK_W), px(h))),
                    self.style.paint(color),
                ));
            }
            let color = if line == current {
                code.gutter_current
            } else {
                code.gutter_text
            };
            let label: SharedString = (line + 1).to_string().into();
            let mut run = self.text_run(label.len(), SpanStyle::default(), false);
            run.color = self.style.paint(color);
            let shaped =
                window
                    .text_system()
                    .shape_line(label, px(self.style.font_size), &[run], None);
            let x = x0 + px(width - 18.0) - shaped.width;
            out.gutter.push((shaped, point(x, y)));
        }
    }

    fn mark_of(&self, line: usize) -> Option<LineMark> {
        let i = self.marks.partition_point(|(l, _)| *l < line);
        self.marks
            .get(i)
            .filter(|(l, _)| *l == line)
            .map(|(_, k)| *k)
    }

    /// Fundo da linha do cursor (só no modo código, sem seleção).
    pub(super) fn current_line(
        &self,
        out: &mut Prepared,
        rows: &Range<usize>,
        top: Pixels,
        bounds: Bounds<Pixels>,
    ) {
        let Some(code) = &self.style.code else {
            return;
        };
        let sel = self.model.selection();
        if !sel.is_empty() {
            return;
        }
        let row = self.layout.row_of(self.model.buffer(), sel.head);
        if !rows.contains(&row) {
            return;
        }
        let lh = self.style.line_height;
        let y = top + px(row as f32 * lh);
        let quad = fill(
            Bounds::new(point(bounds.origin.x, y), size(bounds.size.width, px(lh))),
            self.style.paint(code.current_line),
        );
        out.backgrounds.push(quad);
    }

    /// Ocorrências da busca e seleções que passam pela linha da tela.
    pub(super) fn row_backgrounds(
        &self,
        out: &mut Vec<PaintQuad>,
        row: usize,
        origin: Point<Pixels>,
    ) {
        let buf = self.model.buffer();
        let Some(r) = self.layout.row(buf, row) else {
            return;
        };
        if let Some(code) = &self.style.code {
            let i = self.found.partition_point(|m| m.end < r.range.start);
            for (n, m) in self.found.iter().enumerate().skip(i) {
                if m.start > r.range.end {
                    break;
                }
                let color = if Some(n) == self.found_current {
                    code.found_current
                } else {
                    code.found
                };
                out.extend(self.span_quad(row, &r.range, m, origin, color, false));
            }
        }
        for sel in self.model.selections() {
            let range = sel.range();
            if !range.is_empty() {
                let color = self.style.selection;
                out.extend(self.span_quad(row, &r.range, &range, origin, color, true));
            }
        }
    }

    /// Retângulo de `span` dentro da linha da tela; `newline` = um
    /// pedacinho mostra a quebra quando o trecho passa dela.
    fn span_quad(
        &self,
        row: usize,
        row_range: &Range<usize>,
        span: &Range<usize>,
        origin: Point<Pixels>,
        color: u32,
        newline: bool,
    ) -> Option<PaintQuad> {
        if span.end < row_range.start || span.start > row_range.end {
            return None;
        }
        let buf = self.model.buffer();
        let x0 = self.layout.x_in_row(buf, row, span.start);
        let mut x1 = self.layout.x_in_row(buf, row, span.end);
        if newline && span.end > row_range.end {
            x1 += self.style.font_size * 0.4;
        }
        if x1 <= x0 {
            return None;
        }
        let bounds = Bounds::new(
            point(origin.x + px(x0), origin.y),
            size(px(x1 - x0), px(self.style.line_height)),
        );
        Some(fill(bounds, self.style.paint(color)))
    }

    /// Um cursor por seleção.
    pub(super) fn caret_quads(&self, text: Bounds<Pixels>) -> Vec<PaintQuad> {
        let buf = self.model.buffer();
        self.model
            .selections()
            .iter()
            .map(|s| {
                let row = self.layout.row_of(buf, s.head) as f32;
                let x = self.layout.x_of(buf, s.head) - self.scroll_x;
                let y = text.origin.y + px(row * self.style.line_height - self.scroll_y);
                let bounds = Bounds::new(
                    point(text.origin.x + px(x), y),
                    size(px(2.0), px(self.style.line_height)),
                );
                fill(bounds, self.style.paint(self.style.caret))
            })
            .collect()
    }
}
