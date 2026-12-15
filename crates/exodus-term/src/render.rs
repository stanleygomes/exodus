//! Leitura incremental da grade pela `RenderState` da libghostty-vt.
//!
//! Só as linhas sujas são convertidas; as outras ficam no cache do
//! [`Frame`]. Os buffers são reaproveitados entre quadros (sem alocação
//! no caminho quente depois do primeiro quadro).

use ghostty_vt::render::{
    CellIteration, CellIterator, CursorVisualStyle, Dirty, RowIteration, RowIterator, Snapshot,
};
use ghostty_vt::screen::{CellContentTag, CellWide};
use ghostty_vt::style::{RgbColor, Style, Underline};
use ghostty_vt::{RenderState, Terminal};

use crate::TermError;
use crate::color::Rgb;
use crate::grid::{Cell, CellFlags, Cursor, CursorShape, Frame, Row};

/// Estado de leitura da grade: handles da libghostty-vt + o quadro em cache.
#[derive(Debug)]
pub(crate) struct Renderer {
    state: RenderState,
    rows: RowIterator,
    cells: CellIterator,
    frame: Frame,
}

/// O que vale para todas as células de um quadro.
#[derive(Clone, Copy)]
struct Defaults {
    fg: Rgb,
    bg: Rgb,
}

impl Renderer {
    pub(crate) fn new() -> Result<Self, TermError> {
        Ok(Self {
            state: RenderState::new()?,
            rows: RowIterator::new()?,
            cells: CellIterator::new()?,
            frame: Frame::default(),
        })
    }

    /// Força redesenho total no próximo quadro (ex.: troca de terminal).
    pub(crate) fn invalidate(&mut self) {
        self.frame.rows.clear();
    }

    /// Sincroniza o quadro com o terminal e devolve o quadro.
    pub(crate) fn update(&mut self, terminal: &Terminal) -> Result<&Frame, TermError> {
        let Self {
            state,
            rows,
            cells,
            frame,
        } = self;
        let snapshot = state.update(terminal)?;
        let colors = snapshot.colors()?;
        let defaults = Defaults {
            fg: colors.foreground.into(),
            bg: colors.background.into(),
        };
        let cols = snapshot.cols()?;
        let height = usize::from(snapshot.rows()?);
        let full = snapshot.dirty()? == Dirty::Full
            || frame.cols != cols
            || frame.rows.len() != height
            || frame.foreground != defaults.fg
            || frame.background != defaults.bg;
        frame.cols = cols;
        frame.full = full;
        frame.foreground = defaults.fg;
        frame.background = defaults.bg;
        frame.rows.resize_with(height, Row::default);
        frame.dirty.clear();
        frame.cursor = read_cursor(&snapshot, colors.cursor)?;
        if full || snapshot.dirty()? != Dirty::Clean {
            sync_rows(rows, cells, &snapshot, frame, defaults)?;
        }
        snapshot.clean()?;
        Ok(frame)
    }
}

fn sync_rows(
    rows: &mut RowIterator,
    cells: &mut CellIterator,
    snapshot: &Snapshot<'_>,
    frame: &mut Frame,
    defaults: Defaults,
) -> Result<(), TermError> {
    let mut iter = rows.update(snapshot)?;
    let mut y: u16 = 0;
    while let Some(row) = iter.next() {
        let Some(out) = frame.rows.get_mut(usize::from(y)) else {
            break;
        };
        if frame.full || row.dirty()? {
            read_row(cells, row, out, defaults)?;
            frame.dirty.push(y);
        }
        y = y.saturating_add(1);
    }
    Ok(())
}

fn read_row(
    cells: &mut CellIterator,
    row: &RowIteration<'_>,
    out: &mut Row,
    defaults: Defaults,
) -> Result<(), TermError> {
    out.cells.clear();
    out.clusters.clear();
    let selection = row.selection()?.map(|s| (s.start_x, s.end_x));
    let mut iter = cells.update(row)?;
    let mut x: u16 = 0;
    // Células vizinhas repetem as cores: guarda a última conta.
    let mut last: Option<((Rgb, Rgb), Rgb)> = None;
    while let Some(cell) = iter.next() {
        let selected = selection.is_some_and(|(a, b)| (a..=b).contains(&x));
        let mut read = read_cell(cell, defaults, selected, &mut out.clusters)?;
        let pair = (read.fg, read.bg);
        read.fg = match last {
            Some((p, fg)) if p == pair => fg,
            _ => {
                let fg = crate::contrast::readable(pair.0, pair.1);
                last = Some((pair, fg));
                fg
            }
        };
        out.cells.push(read);
        x = x.saturating_add(1);
    }
    Ok(())
}

fn read_cell(
    cell: &CellIteration<'_>,
    defaults: Defaults,
    selected: bool,
    clusters: &mut String,
) -> Result<Cell, TermError> {
    let raw = cell.raw_cell()?;
    let mut flags = CellFlags::empty();
    match raw.wide()? {
        CellWide::Wide => flags.set(CellFlags::WIDE, true),
        CellWide::SpacerTail | CellWide::SpacerHead => flags.set(CellFlags::SPACER, true),
        CellWide::Narrow => {}
    }
    flags.set(CellFlags::SELECTED, selected);
    let (mut fg, mut bg) = (defaults.fg, None);
    if raw.has_styling()? {
        apply_style(cell.style()?, &mut flags);
        fg = cell.fg_color()?.map_or(defaults.fg, Rgb::from);
        bg = cell.bg_color()?;
    } else if matches!(
        raw.content_tag()?,
        CellContentTag::BgColorPalette | CellContentTag::BgColorRgb
    ) {
        bg = cell.bg_color()?;
    }
    flags.set(CellFlags::DEFAULT_BG, bg.is_none());
    let mut bg = bg.map_or(defaults.bg, Rgb::from);
    if flags.contains(CellFlags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
        flags.set(CellFlags::DEFAULT_BG, false);
    }
    let mut out = Cell::new(' ', fg, bg, flags);
    read_text(cell, &mut out, clusters)?;
    Ok(out)
}

/// Lê o texto da célula: caminho rápido para um codepoint só.
fn read_text(
    cell: &CellIteration<'_>,
    out: &mut Cell,
    clusters: &mut String,
) -> Result<(), TermError> {
    match cell.graphemes_len()? {
        0 => {}
        1 => {
            let code = cell.raw_cell()?.codepoint()?;
            out.ch = char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
        }
        _ => {
            let start = clusters.len();
            cell.graphemes_utf8(clusters)?;
            out.ch = clusters[start..].chars().next().unwrap_or(' ');
            out.set_text(start, clusters.len() - start);
        }
    }
    Ok(())
}

fn apply_style(style: Style, flags: &mut CellFlags) {
    flags.set(CellFlags::BOLD, style.bold);
    flags.set(CellFlags::ITALIC, style.italic);
    flags.set(CellFlags::FAINT, style.faint);
    flags.set(CellFlags::BLINK, style.blink);
    flags.set(CellFlags::INVERSE, style.inverse);
    flags.set(CellFlags::INVISIBLE, style.invisible);
    flags.set(CellFlags::STRIKETHROUGH, style.strikethrough);
    flags.set(CellFlags::UNDERLINE, style.underline != Underline::None);
}

fn read_cursor(snapshot: &Snapshot<'_>, color: Option<RgbColor>) -> Result<Cursor, TermError> {
    let raw = snapshot.cursor()?;
    let shape = match raw.visual_style {
        CursorVisualStyle::Bar => CursorShape::Bar,
        CursorVisualStyle::Underline => CursorShape::Underline,
        CursorVisualStyle::BlockHollow => CursorShape::BlockHollow,
        _ => CursorShape::Block,
    };
    Ok(Cursor {
        pos: raw.viewport.map(|v| (v.x, v.y)),
        visible: raw.visible,
        blinking: raw.blinking,
        shape,
        color: color.map(Rgb::from),
    })
}
