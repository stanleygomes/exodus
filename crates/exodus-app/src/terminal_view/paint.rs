//! Pintura das linhas do cache: fundos, glifos (um `paint_glyph` por
//! célula, sem remoldar), sublinhados/tachados e as células moldadas à parte.

use gpui::{
    App, Bounds, StrikethroughStyle, TextAlign, UnderlineStyle, Window, fill, point, px, size,
};

use super::cache::{CachedRow, RenderCache, hsla};
use super::find::state::Span;
use super::font::TermFont;
use super::metrics::CellSize;

/// Pinta todas as linhas do cache a partir de `origin`.
pub fn paint_rows(
    cache: &RenderCache,
    font: &TermFont,
    (cell, spans): (CellSize, &[Span]),
    origin: gpui::Point<gpui::Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let line_h = px(cell.height);
    let font_size = px(font.size);
    for (y, row) in cache.rows().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let top = origin.y + line_h * (y as f32);
        paint_backgrounds(row, origin.x, top, cell, window);
        paint_matches(spans, y, (origin.x, top), cell, window);
        for p in &row.glyphs {
            let at = point(
                origin.x + px(cell.width * f32::from(p.col)) + p.glyph.at.x,
                top + p.glyph.at.y,
            );
            let _ = window.paint_glyph(at, p.glyph.font, p.glyph.id, font_size, p.color);
        }
        for (col, line) in &row.specials {
            let at = point(origin.x + px(cell.width * f32::from(*col)), top);
            let _ = line.paint(at, line_h, TextAlign::Left, None, window, cx);
        }
        paint_decorations(row, origin.x, top, cell, window);
    }
}

fn paint_backgrounds(
    row: &CachedRow,
    left: gpui::Pixels,
    top: gpui::Pixels,
    cell: CellSize,
    window: &mut Window,
) {
    for (bg, color) in &row.bgs {
        let x = left + px(cell.width * f32::from(bg.col));
        let w = px(cell.width * f32::from(bg.len));
        window.paint_quad(fill(
            Bounds::new(point(x, top), size(w, px(cell.height))),
            *color,
        ));
    }
}

/// Destaque das ocorrências da busca na linha `y`, por cima do fundo e
/// por baixo do texto: todas em amarelo translúcido, a atual em laranja.
fn paint_matches(
    spans: &[Span],
    y: usize,
    (left, top): (gpui::Pixels, gpui::Pixels),
    cell: CellSize,
    window: &mut Window,
) {
    for s in spans.iter().filter(|s| usize::from(s.row) == y) {
        let color = if s.current {
            gpui::hsla(28.0 / 360.0, 0.95, 0.55, 0.70)
        } else {
            gpui::hsla(50.0 / 360.0, 0.90, 0.55, 0.35)
        };
        let x = left + px(cell.width * f32::from(s.col));
        let w = px(cell.width * f32::from(s.len));
        window.paint_quad(fill(
            Bounds::new(point(x, top), size(w, px(cell.height))),
            color,
        ));
    }
}

fn paint_decorations(
    row: &CachedRow,
    left: gpui::Pixels,
    top: gpui::Pixels,
    cell: CellSize,
    window: &mut Window,
) {
    for d in &row.decos {
        let x = left + px(cell.width * f32::from(d.col));
        let width = px(cell.width * f32::from(d.len));
        let color = Some(hsla(d.color));
        if d.strike {
            let at = point(x, top + px(cell.height * 0.5));
            let style = StrikethroughStyle {
                thickness: px(1.0),
                color,
            };
            window.paint_strikethrough(at, width, &style);
        } else {
            let at = point(x, top + px(cell.height * 0.85));
            let style = UnderlineStyle {
                thickness: px(1.0),
                color,
                wavy: false,
            };
            window.paint_underline(at, width, &style);
        }
    }
}
