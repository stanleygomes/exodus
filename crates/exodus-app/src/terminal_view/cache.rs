//! Cache do desenho: uma linha moldada por linha da grade. Só as linhas
//! sujas (`Frame::dirty_rows`) são refeitas; o resto é reaproveitado.

use exodus_term::{CellFlags, Cursor, Frame, Rgb, Row};
use gpui::{
    Hsla, Pixels, Point, Rgba, ShapedLine, SharedString, StrikethroughStyle, TextRun,
    UnderlineStyle, Window, px,
};

use super::font::TermFont;
use super::metrics::CellSize;
use super::runs::{BgRun, Palette, RowText};
use super::selection::WIDE_SPACER;

/// Fundo da seleção (azul do destaque, escurecido).
pub const SELECTION: Rgb = Rgb::new(0x26, 0x4f, 0x78);

/// Uma linha pronta para pintar.
#[derive(Default)]
struct CachedRow {
    line: ShapedLine,
    bgs: Vec<BgRun>,
    chars: Vec<char>,
}

/// O que a vista guarda entre quadros.
#[derive(Default)]
pub struct RenderCache {
    rows: Vec<CachedRow>,
    scratch: RowText,
    runs: Vec<TextRun>,
    origin: Option<Point<Pixels>>,
    background: Rgb,
    foreground: Rgb,
    font: Option<(SharedString, u32)>,
    cursor: Cursor,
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

    /// Sincroniza com o quadro: molda de novo só o que mudou.
    pub fn sync(&mut self, frame: &Frame, font: &TermFont, cell: CellSize, window: &Window) {
        let key = (font.family.clone(), font.size.to_bits());
        let font_changed = self.font.as_ref() != Some(&key);
        let full = frame.is_full_redraw()
            || font_changed
            || self.rows.len() != frame.rows().len()
            || self.background != frame.background();
        self.font = Some(key);
        self.background = frame.background();
        self.foreground = frame.foreground();
        self.cursor = frame.cursor();
        self.rows
            .resize_with(frame.rows().len(), CachedRow::default);
        if full {
            for y in 0..frame.rows().len() {
                self.shape_row(y, &frame.rows()[y], font, cell, window);
            }
        } else {
            for &y in frame.dirty_rows() {
                let y = usize::from(y);
                if let Some(row) = frame.rows().get(y) {
                    self.shape_row(y, row, font, cell, window);
                }
            }
        }
    }

    fn shape_row(&mut self, y: usize, row: &Row, font: &TermFont, cell: CellSize, window: &Window) {
        self.scratch.rebuild(
            row,
            Palette {
                selection: SELECTION,
            },
        );
        self.runs.clear();
        for &(len, s) in &self.scratch.runs {
            let color = hsla(s.fg);
            self.runs.push(TextRun {
                len,
                font: font.font(s.bold, s.italic),
                color,
                background_color: None,
                underline: s.underline.then_some(UnderlineStyle {
                    thickness: px(1.0),
                    color: Some(color),
                    wavy: false,
                }),
                strikethrough: s.strike.then_some(StrikethroughStyle {
                    thickness: px(1.0),
                    color: Some(color),
                }),
            });
        }
        let text = SharedString::from(self.scratch.text.clone());
        let line =
            window
                .text_system()
                .shape_line(text, px(font.size), &self.runs, Some(px(cell.width)));
        let Some(out) = self.rows.get_mut(y) else {
            return;
        };
        out.line = line;
        out.bgs.clone_from(&self.scratch.bgs);
        out.chars.clear();
        out.chars.extend(row.cells().iter().map(|c| {
            if c.flags.contains(CellFlags::SPACER) {
                WIDE_SPACER
            } else {
                c.ch
            }
        }));
    }

    /// Linhas para pintar: (linha moldada, fundos).
    pub fn rows(&self) -> impl Iterator<Item = (&ShapedLine, &[BgRun])> {
        self.rows.iter().map(|r| (&r.line, r.bgs.as_slice()))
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
