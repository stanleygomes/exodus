//! Desenho do editor: mede e quebra as linhas (`layout`), molda só as
//! linhas da tela visíveis com os trechos do realce e pinta seleção,
//! texto e cursor. O fundo é opaco (regra do vidro: texto editável nunca
//! fica sobre transparência).

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, Font, FontStyle, FontWeight,
    GlobalElementId, InspectorElementId, LayoutId, PaintQuad, Pixels, ShapedLine, Style, TextAlign,
    TextRun, UnderlineStyle, Window, fill, point, px, relative, size,
};

use super::highlight::{Span, SpanStyle};
use super::rgba_color;
use super::view::TextEditor;

/// O elemento; o estado fica na vista.
pub struct EditorElement {
    editor: Entity<TextEditor>,
}

impl EditorElement {
    /// Elemento que desenha `editor`.
    #[must_use]
    pub const fn new(editor: Entity<TextEditor>) -> Self {
        Self { editor }
    }
}

/// O que o prepaint deixa para o paint.
#[derive(Default)]
pub struct Prepared {
    lines: Vec<(ShapedLine, gpui::Point<Pixels>)>,
    selection: Vec<PaintQuad>,
    caret: Option<PaintQuad>,
    line_height: Pixels,
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepared;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Prepared {
        let focused = self.editor.read(cx).focus.is_focused(window);
        self.editor
            .update(cx, |ed, _| ed.prepare(bounds, focused, window))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepared: &mut Prepared,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = self.editor.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.editor.clone()),
            cx,
        );
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for quad in prepared.selection.drain(..) {
                window.paint_quad(quad);
            }
            for (line, origin) in &prepared.lines {
                let painted = line.paint(
                    *origin,
                    prepared.line_height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                if let Err(e) = painted {
                    tracing::debug!(error = %e, "linha do editor não pintou");
                }
            }
            if let Some(caret) = prepared.caret.take() {
                window.paint_quad(caret);
            }
        });
    }
}

impl TextEditor {
    /// Quebra, rola até o cursor e molda as linhas visíveis.
    fn prepare(&mut self, bounds: Bounds<Pixels>, focused: bool, window: &mut Window) -> Prepared {
        let pad = px(self.style.padding);
        let text_bounds = Bounds::new(
            point(bounds.origin.x + pad, bounds.origin.y + pad),
            size(
                (bounds.size.width - pad * 2.0).max(px(1.0)),
                (bounds.size.height - pad).max(px(1.0)),
            ),
        );
        self.text_bounds = Some(text_bounds);
        self.relayout(f32::from(text_bounds.size.width), window);
        self.scroll_into_view(f32::from(text_bounds.size.height));
        let lh = self.style.line_height;
        let first = (self.scroll_y / lh).floor().max(0.0) as usize;
        let count = (f32::from(text_bounds.size.height) / lh).ceil() as usize + 1;
        let top = text_bounds.origin.y - px(self.scroll_y);
        let mut out = Prepared {
            line_height: px(lh),
            ..Prepared::default()
        };
        let rows = first..(first + count).min(self.layout.rows().len());
        for row in rows {
            let y = top + px(row as f32 * lh);
            let origin = point(text_bounds.origin.x, y);
            out.lines.push((self.shape_row(row, window), origin));
            out.selection.extend(self.selection_quad(row, origin));
        }
        if focused {
            out.caret = self.caret_quad(text_bounds);
        }
        self.placeholder(&mut out, text_bounds, window);
        out
    }

    fn relayout(&mut self, width: f32, window: &mut Window) {
        let ts = window.text_system().clone();
        let font_id = ts.resolve_font(&self.font(SpanStyle::default()));
        let size = px(self.style.font_size);
        let fallback = self.style.font_size * 0.6;
        let mut measure = |c: char| {
            ts.advance(font_id, size, c)
                .map_or(fallback, |s| f32::from(s.width))
        };
        let version = self.model.version();
        self.layout
            .update(self.model.buffer(), version, width, &mut measure);
        if self.spans_version != Some(version) {
            self.spans = self.highlighter.highlight(self.model.buffer());
            self.spans_version = Some(version);
        }
    }

    fn scroll_into_view(&mut self, height: f32) {
        let lh = self.style.line_height;
        let total = self.layout.rows().len() as f32 * lh;
        if self.autoscroll {
            self.autoscroll = false;
            let y = self.layout.row_of(self.model.selection().head) as f32 * lh;
            if y < self.scroll_y {
                self.scroll_y = y;
            } else if y + lh > self.scroll_y + height {
                self.scroll_y = y + lh - height;
            }
        }
        self.scroll_y = self.scroll_y.clamp(0.0, (total - height + lh).max(0.0));
    }

    fn font(&self, style: SpanStyle) -> Font {
        let mut font = gpui::font(self.style.font_family.clone());
        if style.bold {
            font.weight = FontWeight::BOLD;
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        font
    }

    fn shape_row(&self, row: usize, window: &mut Window) -> ShapedLine {
        let Some(r) = self.layout.rows().get(row) else {
            return window
                .text_system()
                .shape_line("".into(), px(self.style.font_size), &[], None);
        };
        let buf = self.model.buffer();
        let text = buf.slice(r.range.clone());
        let line_start = buf.line_range(r.line).start;
        let spans = self.spans.get(r.line).map_or(&[][..], Vec::as_slice);
        let runs = self.runs(&r.range, line_start, spans, &text);
        window
            .text_system()
            .shape_line(text.into(), px(self.style.font_size), &runs, None)
    }

    /// Trechos de mesma aparência da linha da tela `range` (realce + o
    /// sublinhado do texto em composição).
    fn runs(
        &self,
        range: &Range<usize>,
        line_start: usize,
        spans: &[Span],
        text: &str,
    ) -> Vec<TextRun> {
        let marked = self.model.marked();
        let mut cuts = vec![range.start, range.end];
        for s in spans {
            cuts.extend([line_start + s.range.start, line_start + s.range.end]);
        }
        if let Some(m) = &marked {
            cuts.extend([m.start, m.end]);
        }
        cuts.retain(|c| range.contains(c) || *c == range.end);
        cuts.retain(|c| text.is_char_boundary(c - range.start));
        cuts.sort_unstable();
        cuts.dedup();
        cuts.windows(2)
            .map(|w| {
                let style = spans
                    .iter()
                    .find(|s| {
                        (line_start + s.range.start..line_start + s.range.end).contains(&w[0])
                    })
                    .map_or_else(SpanStyle::default, |s| s.style);
                let in_mark = marked.as_ref().is_some_and(|m| m.contains(&w[0]));
                self.text_run(w[1] - w[0], style, in_mark)
            })
            .collect()
    }

    fn text_run(&self, len: usize, style: SpanStyle, marked: bool) -> TextRun {
        let color = rgba_color(style.color.unwrap_or(self.style.text));
        TextRun {
            len,
            font: self.font(style),
            color,
            background_color: style.background.map(rgba_color),
            underline: marked.then_some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: None,
        }
    }

    fn selection_quad(&self, row: usize, origin: gpui::Point<Pixels>) -> Option<PaintQuad> {
        let sel = self.model.selection().range();
        let r = self.layout.rows().get(row)?;
        if sel.is_empty() || sel.end < r.range.start || sel.start > r.range.end {
            return None;
        }
        let buf = self.model.buffer();
        let x0 = self.layout.x_in_row(buf, row, sel.start);
        let mut x1 = self.layout.x_in_row(buf, row, sel.end);
        // A seleção passa da quebra: um pedacinho mostra o `\n`.
        if sel.end > r.range.end {
            x1 += self.style.font_size * 0.4;
        }
        if x1 <= x0 {
            return None;
        }
        let bounds = Bounds::new(
            point(origin.x + px(x0), origin.y),
            size(px(x1 - x0), px(self.style.line_height)),
        );
        Some(fill(bounds, rgba_color(self.style.selection)))
    }

    fn caret_quad(&self, text: Bounds<Pixels>) -> Option<PaintQuad> {
        let head = self.model.selection().head;
        let row = self.layout.row_of(head) as f32;
        let x = self.layout.x_of(self.model.buffer(), head);
        let y = text.origin.y + px(row * self.style.line_height - self.scroll_y);
        let bounds = Bounds::new(
            point(text.origin.x + px(x), y),
            size(px(2.0), px(self.style.line_height)),
        );
        Some(fill(bounds, rgba_color(self.style.caret)))
    }

    fn placeholder(&self, out: &mut Prepared, text: Bounds<Pixels>, window: &mut Window) {
        let Some(hint) = self.style.placeholder.clone() else {
            return;
        };
        if !self.model.buffer().is_empty() {
            return;
        }
        let mut run = self.text_run(hint.len(), SpanStyle::default(), false);
        run.color = rgba_color(self.style.placeholder_color);
        let line = window
            .text_system()
            .shape_line(hint, px(self.style.font_size), &[run], None);
        out.lines = vec![(line, text.origin)];
    }
}
