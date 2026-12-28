//! Desenho do editor: põe a quebra em dia com o diário de trocas
//! (`layout`), realça só as linhas visíveis, molda só as linhas da tela
//! visíveis e pinta fundos (linha atual, busca, seleções), texto, números
//! de linha (`gutter.rs`) e cursores. O fundo é opaco (regra do vidro:
//! texto editável nunca fica sobre transparência).

use std::ops::Range;

use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, Font, FontStyle, FontWeight,
    GlobalElementId, InspectorElementId, LayoutId, PaintQuad, Pixels, ShapedLine, Style, TextAlign,
    TextRun, UnderlineStyle, Window, point, px, relative, size,
};

use super::highlight::{Span, SpanStyle};
use super::measure::{Measure, xs_from_glyphs};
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
    pub(super) backgrounds: Vec<PaintQuad>,
    pub(super) lines: Vec<(ShapedLine, gpui::Point<Pixels>)>,
    pub(super) gutter: Vec<(ShapedLine, gpui::Point<Pixels>)>,
    pub(super) gutter_quads: Vec<PaintQuad>,
    pub(super) carets: Vec<PaintQuad>,
    pub(super) line_height: Pixels,
    /// Área do texto (o texto rolado para o lado não pinta nos números).
    pub(super) text_clip: Option<Bounds<Pixels>>,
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
        self.editor.update(cx, |ed, cx| {
            let lit = ed.sync_caret_blink(focused, window, cx);
            ed.prepare(bounds, focused && lit, window)
        })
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
        let lh = prepared.line_height;
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for quad in prepared.gutter_quads.drain(..) {
                window.paint_quad(quad);
            }
            paint_lines(&prepared.gutter, lh, window, cx);
            let clip = prepared.text_clip.unwrap_or(bounds);
            window.with_content_mask(Some(gpui::ContentMask { bounds: clip }), |window| {
                for quad in prepared.backgrounds.drain(..) {
                    window.paint_quad(quad);
                }
                paint_lines(&prepared.lines, lh, window, cx);
                for caret in prepared.carets.drain(..) {
                    window.paint_quad(caret);
                }
            });
        });
    }
}

fn paint_lines(
    lines: &[(ShapedLine, gpui::Point<Pixels>)],
    lh: Pixels,
    window: &mut Window,
    cx: &mut App,
) {
    for (line, origin) in lines {
        if let Err(e) = line.paint(*origin, lh, TextAlign::Left, None, window, cx) {
            tracing::debug!(error = %e, "linha do editor não pintou");
        }
    }
}

/// Mede com a fonte do editor: caractere a caractere (mono) ou a linha
/// inteira moldada pelo GPUI (proporcional, com kerning).
struct FontMeasure {
    ts: std::rc::Rc<gpui::WindowTextSystem>,
    font_id: gpui::FontId,
    size: Pixels,
    run: TextRun,
}

impl Measure for FontMeasure {
    fn char_width(&mut self, c: char) -> f32 {
        let fallback = f32::from(self.size) * 0.6;
        self.ts
            .advance(self.font_id, self.size, c)
            .map_or(fallback, |s| f32::from(s.width))
    }

    fn line_xs(&mut self, line: &str) -> Vec<f32> {
        let run = TextRun {
            len: line.len(),
            ..self.run.clone()
        };
        let layout = self
            .ts
            .layout_line(line, self.size, std::slice::from_ref(&run), None);
        let mut glyphs: Vec<(usize, f32)> = layout
            .runs
            .iter()
            .flat_map(|r| &r.glyphs)
            .map(|g| (g.index, f32::from(g.position.x)))
            .collect();
        xs_from_glyphs(line, &mut glyphs, f32::from(layout.width))
    }
}

impl TextEditor {
    /// Quebra, realça, rola até o cursor e molda as linhas visíveis.
    fn prepare(&mut self, bounds: Bounds<Pixels>, focused: bool, window: &mut Window) -> Prepared {
        let pad = px(self.style.padding);
        let gutter = px(self.gutter_width(window));
        let text_bounds = Bounds::new(
            point(bounds.origin.x + pad + gutter, bounds.origin.y + pad),
            size(
                (bounds.size.width - pad * 2.0 - gutter).max(px(1.0)),
                (bounds.size.height - pad).max(px(1.0)),
            ),
        );
        self.text_bounds = Some(text_bounds);
        self.relayout(f32::from(text_bounds.size.width), window);
        let (w, h) = (
            f32::from(text_bounds.size.width),
            f32::from(text_bounds.size.height),
        );
        self.scroll_into_view(h, w);
        let lh = self.style.line_height;
        let first = (self.scroll_y / lh).floor().max(0.0) as usize;
        let count = (h / lh).ceil() as usize + 1;
        let rows = first..(first + count).min(self.layout.row_count());
        self.highlight_rows(&rows);
        let mut out = Prepared {
            line_height: px(lh),
            text_clip: Some(Bounds::new(
                point(text_bounds.origin.x - px(2.0), bounds.origin.y),
                size(text_bounds.size.width + px(2.0) + pad, bounds.size.height),
            )),
            ..Prepared::default()
        };
        let top = text_bounds.origin.y - px(self.scroll_y);
        let left = text_bounds.origin.x - px(self.scroll_x);
        self.current_line(&mut out, &rows, top, bounds);
        self.indent_guides(&mut out, &rows, top, left);
        self.bracket_frames(&mut out, &rows, top, left);
        for row in rows.clone() {
            let origin = point(left, top + px(row as f32 * lh));
            out.lines.push((self.shape_row(row, window), origin));
            self.row_backgrounds(&mut out.backgrounds, row, origin);
        }
        self.paint_gutter(&mut out, &rows, bounds, top, window);
        if focused {
            out.carets = self.caret_quads(text_bounds);
        }
        self.placeholder(&mut out, text_bounds, window);
        out
    }

    fn relayout(&mut self, width: f32, window: &mut Window) {
        let ts = window.text_system().clone();
        let mut measure = FontMeasure {
            font_id: ts.resolve_font(&self.font(SpanStyle::default())),
            ts,
            size: px(self.style.font_size),
            run: self.text_run(0, SpanStyle::default(), false),
        };
        let changes = self.model.take_changes();
        let version = self.model.version();
        let wrap = self.wrap.then_some(width);
        let buffer = self.model.buffer();
        self.layout
            .update(buffer, version, &changes, wrap, &mut measure);
        if !changes.is_empty() {
            self.highlighter.edited(buffer, &changes);
        }
    }

    /// Realce das linhas lógicas das linhas da tela `rows` (só elas,
    /// quando o realce sabe fazer assim).
    fn highlight_rows(&mut self, rows: &Range<usize>) {
        let version = self.model.version();
        let first = self.layout.line_of_row(rows.start);
        let last = self.layout.line_of_row(rows.end.saturating_sub(1));
        let lines = first..last + 1;
        let key = Some((version, lines.clone()));
        if self.spans_key == key {
            return;
        }
        let buffer = self.model.buffer();
        if let Some(spans) = self.highlighter.visible(buffer, lines.clone()) {
            self.spans = spans;
            self.spans_first = lines.start;
        } else if self.spans_key.as_ref().map(|k| k.0) != Some(version) {
            self.spans = self.highlighter.highlight(buffer);
            self.spans_first = 0;
        }
        self.spans_key = key;
    }

    fn scroll_into_view(&mut self, height: f32, width: f32) {
        let lh = self.style.line_height;
        let total = self.layout.row_count() as f32 * lh;
        if self.autoscroll {
            self.autoscroll = false;
            let (b, head) = (self.model.buffer(), self.model.selection().head);
            let y = self.layout.row_of(b, head) as f32 * lh;
            if y < self.scroll_y {
                self.scroll_y = y;
            } else if y + lh > self.scroll_y + height {
                self.scroll_y = y + lh - height;
            }
            if !self.wrap {
                let x = self.layout.x_of(b, head);
                let margin = self.style.font_size * 2.0;
                if x < self.scroll_x {
                    self.scroll_x = (x - margin).max(0.0);
                } else if x > self.scroll_x + width - margin {
                    self.scroll_x = x - width + margin;
                }
            }
        }
        self.scroll_y = self.scroll_y.clamp(0.0, (total - height + lh).max(0.0));
        if self.wrap {
            self.scroll_x = 0.0;
        }
        self.scroll_x = self.scroll_x.max(0.0);
    }

    fn font(&self, style: SpanStyle) -> Font {
        let mut font = gpui::font(self.style.font_family.clone());
        // Ligadura junta `->` num glifo só e desalinha a grade de colunas
        // (na mono, cursor e seleção medem caractere a caractere).
        font.features = gpui::FontFeatures::disable_ligatures();
        if style.bold {
            font.weight = FontWeight::BOLD;
        }
        if style.italic {
            font.style = FontStyle::Italic;
        }
        font
    }

    fn shape_row(&self, row: usize, window: &mut Window) -> ShapedLine {
        let buf = self.model.buffer();
        let Some(r) = self.layout.row(buf, row) else {
            return window
                .text_system()
                .shape_line("".into(), px(self.style.font_size), &[], None);
        };
        let text = buf.slice(r.range.clone());
        let line_start = buf.line_start(r.line);
        let spans = r
            .line
            .checked_sub(self.spans_first)
            .and_then(|i| self.spans.get(i))
            .map_or(&[][..], Vec::as_slice);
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

    pub(super) fn text_run(&self, len: usize, style: SpanStyle, marked: bool) -> TextRun {
        let color = self.style.paint(style.color.unwrap_or(self.style.text));
        TextRun {
            len,
            font: self.font(style),
            color,
            background_color: style.background.map(|c| self.style.paint(c)),
            underline: marked.then_some(UnderlineStyle {
                color: Some(color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: None,
        }
    }

    fn placeholder(&self, out: &mut Prepared, text: Bounds<Pixels>, window: &mut Window) {
        let Some(hint) = self.style.placeholder.clone() else {
            return;
        };
        if !self.model.buffer().is_empty() {
            return;
        }
        let mut run = self.text_run(hint.len(), SpanStyle::default(), false);
        run.color = self.style.paint(self.style.placeholder_color);
        let line = window
            .text_system()
            .shape_line(hint, px(self.style.font_size), &[run], None);
        out.lines = vec![(line, text.origin)];
    }
}
