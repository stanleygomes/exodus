//! Cache do desenho. Terminal é grade monoespaçada: em vez de moldar uma
//! linha inteira (caro, e refeito toda vez que o texto muda), cada célula
//! vira um glifo já resolvido por (caractere, estilo) e a cor é aplicada na
//! pintura. Só o que o ligamento ou a fonte de reserva exigem (grafemas
//! compostos, emoji, caractere sem glifo próprio) cai no `shape_line`.
//! Só as linhas sujas (`Frame::dirty_rows`) são refeitas.

use std::collections::HashMap;

use exodus_term::{CellFlags, Cursor, CursorShape, Frame, Rgb, Row};
use gpui::{
    FontId, GlyphId, Hsla, Pixels, Point, Rgba, ShapedLine, SharedString, TextRun, Window, point,
    px,
};

use super::font::TermFont;
use super::metrics::CellSize;
use super::runs::{BgRun, DecoRun, PaintCell, Palette, RowText};
use super::selection::WIDE_SPACER;

/// Fundo da seleção (azul do destaque, escurecido).
pub const SELECTION: Rgb = Rgb::new(0x26, 0x4f, 0x78);

/// Glifo resolvido: fonte, id e onde fica a origem dele na célula.
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    /// Fonte (pode ser a de reserva do caractere).
    pub font: FontId,
    /// Id do glifo.
    pub id: GlyphId,
    /// Deslocamento da origem (linha de base) em relação ao canto da célula.
    pub at: Point<Pixels>,
}

/// Glifo numa coluna, com a cor já convertida.
#[derive(Debug, Clone, Copy)]
pub struct Placed {
    /// Coluna.
    pub col: u16,
    /// Glifo.
    pub glyph: Glyph,
    /// Cor do texto.
    pub color: Hsla,
}

/// Uma linha pronta para pintar.
#[derive(Default)]
pub struct CachedRow {
    /// Glifos simples.
    pub glyphs: Vec<Placed>,
    /// Células moldadas à parte (coluna, linha moldada).
    pub specials: Vec<(u16, ShapedLine)>,
    /// Fundos (cor já convertida).
    pub bgs: Vec<(BgRun, Hsla)>,
    /// Sublinhados e tachados.
    pub decos: Vec<DecoRun>,
    chars: Vec<char>,
}

/// Resolução de glifos por (caractere, negrito, itálico).
#[derive(Default)]
struct GlyphTable {
    ascii: Vec<Option<Option<Glyph>>>,
    other: HashMap<(char, u8), Option<Glyph>>,
}

impl GlyphTable {
    fn clear(&mut self) {
        self.ascii.clear();
        self.ascii.resize(128 * 4, None);
        self.other.clear();
    }

    fn get(&self, ch: char, style: u8) -> Option<Option<Glyph>> {
        if ch.is_ascii() {
            self.ascii
                .get(usize::from(style) * 128 + ch as usize)
                .copied()
                .flatten()
        } else {
            self.other.get(&(ch, style)).copied()
        }
    }

    fn put(&mut self, ch: char, style: u8, glyph: Option<Glyph>) {
        if ch.is_ascii() {
            if let Some(slot) = self.ascii.get_mut(usize::from(style) * 128 + ch as usize) {
                *slot = Some(glyph);
            }
        } else {
            self.other.insert((ch, style), glyph);
        }
    }
}

/// O que a vista guarda entre quadros.
#[derive(Default)]
pub struct RenderCache {
    rows: Vec<CachedRow>,
    scratch: RowText,
    glyphs: GlyphTable,
    origin: Option<Point<Pixels>>,
    background: Rgb,
    foreground: Rgb,
    font: Option<(SharedString, u32, u32)>,
    cursor: Cursor,
    /// Refazer todas as linhas no próximo quadro (tema trocado).
    stale: bool,
    /// Formato do cursor quando o programa não pede outro (config).
    default_shape: Option<CursorShape>,
}

/// Converte para a cor do GPUI.
#[must_use]
pub fn hsla(c: Rgb) -> Hsla {
    Rgba {
        r: f32::from(c.r) / 255.0,
        g: f32::from(c.g) / 255.0,
        b: f32::from(c.b) / 255.0,
        a: 1.0,
    }
    .into()
}

impl RenderCache {
    /// Fundo padrão do terminal (tema).
    #[must_use]
    pub fn background(&self) -> Hsla {
        hsla(self.background)
    }

    /// Cor de texto padrão.
    #[must_use]
    pub const fn foreground(&self) -> Rgb {
        self.foreground
    }

    /// Cursor do último quadro.
    #[must_use]
    pub const fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Fundo padrão como `Rgb`.
    #[must_use]
    pub const fn background_rgb(&self) -> Rgb {
        self.background
    }

    /// Canto superior esquerdo da grade no último quadro.
    #[must_use]
    pub const fn origin(&self) -> Option<Point<Pixels>> {
        self.origin
    }

    pub(super) fn set_origin(&mut self, origin: Point<Pixels>) {
        self.origin = Some(origin);
    }

    /// Caracteres da linha `row` (um por coluna), para achar palavras.
    #[must_use]
    pub fn row_chars(&self, row: u16) -> Vec<char> {
        self.rows
            .get(usize::from(row))
            .map(|r| r.chars.clone())
            .unwrap_or_default()
    }

    /// `true` se `needle` aparece numa linha (só para os benchmarks).
    #[must_use]
    pub fn contains(&self, needle: &str) -> bool {
        self.rows
            .iter()
            .any(|r| r.chars.iter().collect::<String>().contains(needle))
    }

    /// O tema mudou: todas as linhas são refeitas no próximo quadro.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Formato do cursor do config (vale quando o programa não pede outro).
    pub fn set_default_shape(&mut self, shape: CursorShape) {
        self.default_shape = Some(shape);
    }

    /// Sincroniza com o quadro: refaz só o que mudou.
    pub fn sync(&mut self, frame: &Frame, font: &TermFont, cell: CellSize, window: &Window) {
        let key = (
            font.family.clone(),
            font.size.to_bits(),
            cell.height.to_bits(),
        );
        let font_changed = self.font.as_ref() != Some(&key);
        if font_changed {
            self.glyphs.clear();
        }
        let full = std::mem::take(&mut self.stale)
            || frame.is_full_redraw()
            || font_changed
            || self.rows.len() != frame.rows().len()
            || self.background != frame.background();
        self.font = Some(key);
        self.background = frame.background();
        self.foreground = frame.foreground();
        self.cursor = frame.cursor();
        if let (Some(shape), CursorShape::Block) = (self.default_shape, self.cursor.shape) {
            self.cursor.shape = shape;
        }
        self.rows
            .resize_with(frame.rows().len(), CachedRow::default);
        if full {
            for y in 0..frame.rows().len() {
                self.build_row(y, &frame.rows()[y], font, cell, window);
            }
        } else {
            for &y in frame.dirty_rows() {
                let y = usize::from(y);
                if let Some(row) = frame.rows().get(y) {
                    self.build_row(y, row, font, cell, window);
                }
            }
        }
    }

    fn build_row(&mut self, y: usize, row: &Row, font: &TermFont, cell: CellSize, window: &Window) {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.rebuild(
            row,
            Palette {
                selection: SELECTION,
            },
        );
        let Some(mut out) = self.rows.get_mut(y).map(std::mem::take) else {
            self.scratch = scratch;
            return;
        };
        out.glyphs.clear();
        out.specials.clear();
        let mut last: Option<(Rgb, Hsla)> = None;
        for c in &scratch.cells {
            let rgb = c.style.fg;
            let color = match last {
                Some((prev, h)) if prev == rgb => h,
                _ => hsla(rgb),
            };
            last = Some((rgb, color));
            match self.glyph_for(c, font, cell, window) {
                Some(glyph) => out.glyphs.push(Placed {
                    col: c.col,
                    glyph,
                    color,
                }),
                None => out
                    .specials
                    .push((c.col, shape_special(c, color, font, cell, window))),
            }
        }
        out.bgs.clear();
        out.bgs
            .extend(scratch.bgs.iter().map(|b| (*b, hsla(b.color))));
        out.decos.clone_from(&scratch.decos);
        self.scratch = scratch;
        out.chars.clear();
        out.chars.extend(row.cells().iter().map(|c| {
            if c.flags.contains(CellFlags::SPACER) {
                WIDE_SPACER
            } else {
                c.ch
            }
        }));
        if let Some(slot) = self.rows.get_mut(y) {
            *slot = out;
        }
    }

    /// Glifo simples da célula; `None` = precisa de `shape_line`.
    fn glyph_for(
        &mut self,
        c: &PaintCell,
        font: &TermFont,
        cell: CellSize,
        window: &Window,
    ) -> Option<Glyph> {
        if c.cluster.is_some() {
            return None;
        }
        let style = u8::from(c.style.bold) | (u8::from(c.style.italic) << 1);
        if let Some(found) = self.glyphs.get(c.ch, style) {
            return found;
        }
        let found = resolve_glyph(c.ch, c.style.bold, c.style.italic, font, cell, window);
        self.glyphs.put(c.ch, style, found);
        found
    }

    /// Linhas para pintar, de cima para baixo.
    pub fn rows(&self) -> impl Iterator<Item = &CachedRow> {
        self.rows.iter()
    }

    /// Células que o caractere em (`col`, `row`) ocupa: 2 se for largo.
    #[must_use]
    pub fn cell_span(&self, col: u16, row: u16) -> u16 {
        if self.cell_char(col.saturating_add(1), row) == Some(WIDE_SPACER) {
            2
        } else {
            1
        }
    }

    /// Texto da célula (para redesenhar sob o cursor de bloco).
    #[must_use]
    pub fn cell_char(&self, col: u16, row: u16) -> Option<char> {
        self.rows
            .get(usize::from(row))?
            .chars
            .get(usize::from(col))
            .copied()
    }
}

/// Molda um caractere sozinho e, se der um glifo só (sem emoji), guarda.
fn resolve_glyph(
    ch: char,
    bold: bool,
    italic: bool,
    font: &TermFont,
    cell: CellSize,
    window: &Window,
) -> Option<Glyph> {
    let text = SharedString::from(ch.to_string());
    let run = TextRun {
        len: text.len(),
        font: font.font(bold, italic),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, px(font.size), &[run], Some(px(cell.width)));
    let [shaped] = line.runs.as_slice() else {
        return None;
    };
    let mut glyphs = shaped.glyphs.iter();
    let g = glyphs.next()?;
    if g.is_emoji || glyphs.next().is_some() {
        return None;
    }
    let pad = (px(cell.height) - line.ascent - line.descent) / 2.0;
    Some(Glyph {
        font: shaped.font_id,
        id: g.id,
        at: point(g.position.x, pad + line.ascent + g.position.y),
    })
}

/// Célula que não cabe no caminho rápido: molda o grafema com a cor dela.
fn shape_special(
    c: &PaintCell,
    color: Hsla,
    font: &TermFont,
    cell: CellSize,
    window: &Window,
) -> ShapedLine {
    let text = SharedString::from(c.cluster.clone().unwrap_or_else(|| c.ch.to_string()));
    let run = TextRun {
        len: text.len(),
        font: font.font(c.style.bold, c.style.italic),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text, px(font.size), &[run], Some(px(cell.width)))
}
