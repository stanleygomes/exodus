//! Elemento do GPUI que pinta a grade: fundos (um retângulo por trecho de
//! mesma cor), texto (uma linha moldada por linha da grade, do cache) e
//! cursor. Ideia própria; nada copiado do terminal do Zed (GPL).

use std::time::{Duration, Instant};

use exodus_term::{CursorShape, Rgb};
use gpui::{
    App, Bounds, Element, ElementId, ElementInputHandler, Entity, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Point, Style, TextAlign, TextRun, Window, fill, outline,
    point, px, relative, size,
};

use super::TerminalView;
pub use super::cache::{RenderCache, hsla};
use super::font::{LINE_HEIGHT, TermFont};
use super::metrics::{CellSize, PADDING};

/// O elemento; o estado fica na vista.
pub struct TerminalElement {
    view: Entity<TerminalView>,
}

impl TerminalElement {
    /// Elemento que pinta `view`.
    #[must_use]
    pub const fn new(view: Entity<TerminalView>) -> Self {
        Self { view }
    }
}

/// O que o prepaint deixa para o paint.
pub struct Prepared {
    started: Instant,
    shaped: Duration,
    cell: CellSize,
}

impl Element for TerminalElement {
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
        let started = Instant::now();
        let cell = self.view.update(cx, |v, cx| v.prepare(bounds, window, cx));
        Prepared {
            started,
            shaped: started.elapsed(),
            cell,
        }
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
        let focus = self.view.read(cx).focus.clone();
        window.handle_input(
            &focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        let (active, lit) = self.view.read(cx).cursor_state();
        let focused = active && focus.is_focused(window);
        let cell = prepared.cell;
        // O cache sai da vista durante a pintura (a pintura precisa de `cx`).
        let (painter, font, spans, underline, preedit) = self.view.update(cx, |v, _| {
            let underline = v.paths.underline.clone();
            (
                std::mem::take(&mut v.cache),
                v.font.clone(),
                v.find_spans(),
                underline,
                v.preedit.clone(),
            )
        });
        let grid = Grid {
            cache: &painter,
            font: &font,
            cell,
            spans: &spans,
            underline,
            preedit: preedit.filter(|_| focused),
        };
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            grid.paint((focused, lit), window, cx);
        });
        self.view.update(cx, |v, _| v.cache = painter);
        let (elapsed, shaped) = (prepared.started.elapsed(), prepared.shaped);
        self.view.update(cx, |v, _| {
            v.stats.record(elapsed);
            let live = v.status == super::Status::Live;
            v.probe.frame_painted(elapsed, shaped, live);
        });
    }
}

impl TerminalView {
    /// Mede a célula, calcula a grade que cabe e molda as linhas sujas.
    fn prepare(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> CellSize {
        let cell = self.measure_cell(window);
        self.scale = window.scale_factor();
        let origin = bounds.origin + point(px(PADDING), px(PADDING));
        self.cache.set_origin(origin);
        let avail_w = f32::from(bounds.size.width) - 2.0 * PADDING;
        let avail_h = f32::from(bounds.size.height) - 2.0 * PADDING;
        let fit = cell.grid_for(avail_w, avail_h);
        if self.fit != Some(fit) {
            self.fit = Some(fit);
            self.request_resize(cx);
        }
        match self.term.frame() {
            Ok(frame) => self.cache.sync(frame, &self.font, cell, window),
            Err(e) => tracing::warn!(error = %e, "quadro do terminal falhou"),
        }
        // O cursor pode ter aparecido ou sumido neste quadro.
        self.sync_blink(cx);
        cell
    }

    fn measure_cell(&mut self, window: &Window) -> CellSize {
        if let Some(cell) = self.cell {
            return cell;
        }
        let ts = window.text_system();
        let id = ts.resolve_font(&self.font.font(false, false));
        let size = px(self.font.size);
        let width = ts
            .advance(id, size, 'M')
            .map_or(self.font.size * 0.6, |a| f32::from(a.width));
        let cell = CellSize {
            width,
            height: (self.font.size * LINE_HEIGHT).round(),
        };
        tracing::debug!(?cell, "célula medida");
        self.cell = Some(cell);
        cell
    }
}

/// O que a pintura lê.
struct Grid<'a> {
    cache: &'a RenderCache,
    font: &'a TermFont,
    cell: CellSize,
    /// Ocorrências da busca na viewport.
    spans: &'a [super::find::state::Span],
    /// Caminho sob o mouse com Ctrl (linha, colunas).
    underline: Option<(u16, std::ops::Range<usize>)>,
    /// Texto em composição no IME (só com foco).
    preedit: Option<String>,
}

impl Grid<'_> {
    fn paint(&self, (focused, lit): (bool, bool), window: &mut Window, cx: &mut App) {
        let cell = self.cell;
        let Some(origin) = self.cache.origin() else {
            return;
        };
        super::paint::paint_rows(
            self.cache,
            self.font,
            (cell, self.spans),
            origin,
            window,
            cx,
        );
        if let Some(text) = &self.preedit {
            super::ime::paint_preedit(text, self.cache, (self.font, cell), window, cx);
        } else if lit || !focused {
            self.paint_cursor(origin, focused, window, cx);
        }
        if let Some((row, cols)) = &self.underline {
            #[allow(clippy::cast_precision_loss)]
            let at = point(
                origin.x + px(cell.width * cols.start as f32),
                origin.y + px(cell.height * (f32::from(*row) + 1.0) - 1.5),
            );
            #[allow(clippy::cast_precision_loss)]
            let w = px(cell.width * cols.len() as f32);
            window.paint_quad(fill(
                Bounds::new(at, gpui::size(w, px(1.0))),
                crate::app::theme::color(crate::app::theme::TEXT),
            ));
        }
    }

    fn paint_cursor(
        &self,
        origin: Point<Pixels>,
        focused: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let cell = self.cell;
        let cursor = self.cache.cursor();
        let (Some((col, row)), true) = (cursor.pos, cursor.visible) else {
            return;
        };
        let color = cursor.color.unwrap_or(self.cache.foreground());
        let at = origin
            + point(
                px(cell.width * f32::from(col)),
                px(cell.height * f32::from(row)),
            );
        // Sobre um caractere largo o cursor cobre as duas células.
        let span = f32::from(self.cache.cell_span(col, row));
        let full = size(px(cell.width * span), px(cell.height));
        let shape = if focused {
            cursor.shape
        } else {
            CursorShape::BlockHollow
        };
        match shape {
            CursorShape::Block => {
                window.paint_quad(fill(Bounds::new(at, full), hsla(color)));
                let over = (col, row, full.width);
                self.paint_char_over(over, at, self.cache.background_rgb(), window, cx);
            }
            CursorShape::BlockHollow => {
                window.paint_quad(outline(
                    Bounds::new(at, full),
                    hsla(color),
                    gpui::BorderStyle::Solid,
                ));
            }
            CursorShape::Bar => {
                window.paint_quad(fill(
                    Bounds::new(at, size(px(2.0), full.height)),
                    hsla(color),
                ));
            }
            CursorShape::Underline => {
                let y = at.y + full.height - px(2.0);
                window.paint_quad(fill(
                    Bounds::new(point(at.x, y), size(full.width, px(2.0))),
                    hsla(color),
                ));
            }
        }
    }

    /// Redesenha o caractere sob o cursor de bloco na cor do fundo.
    fn paint_char_over(
        &self,
        (col, row, width): (u16, u16, Pixels),
        at: Point<Pixels>,
        color: Rgb,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(ch) = self
            .cache
            .cell_char(col, row)
            .filter(|c| !c.is_whitespace() && *c != super::selection::WIDE_SPACER)
        else {
            return;
        };
        let cell = self.cell;
        let text: gpui::SharedString = ch.to_string().into();
        let run = TextRun {
            len: text.len(),
            font: self.font.font(false, false),
            color: hsla(color),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text, px(self.font.size), &[run], Some(width));
        let _ = line.paint(at, px(cell.height), TextAlign::Left, None, window, cx);
    }
}
