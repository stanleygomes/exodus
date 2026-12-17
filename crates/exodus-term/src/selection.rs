//! Seleção e extração de texto (copiar).

use ghostty_vt::fmt::{Format, FormatterOptions};
use ghostty_vt::selection::Selection;
use ghostty_vt::terminal::{Point, PointCoordinate};

use crate::TermError;
use crate::term::{Term, format};

/// Uma posição no conteúdo inteiro (histórico + tela): coluna e linha
/// (0 = primeira linha do histórico). Não muda quando a viewport rola.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct ScreenPos {
    /// Linha (vem antes: a ordem é a de leitura).
    pub row: u32,
    /// Coluna.
    pub col: u16,
}

impl ScreenPos {
    /// Cria uma posição.
    #[must_use]
    pub const fn new(col: u16, row: u32) -> Self {
        Self { row, col }
    }

    fn point(self) -> Point {
        Point::Screen(PointCoordinate {
            x: self.col,
            y: self.row,
        })
    }
}

/// Uma posição na viewport: coluna e linha (0 = topo visível).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GridPos {
    /// Coluna.
    pub col: u16,
    /// Linha da viewport.
    pub row: u16,
}

impl GridPos {
    /// Cria uma posição.
    #[must_use]
    pub const fn new(col: u16, row: u16) -> Self {
        Self { col, row }
    }

    pub(crate) fn point(self) -> Point {
        Point::Viewport(PointCoordinate {
            x: self.col,
            y: u32::from(self.row),
        })
    }
}

impl Term {
    /// Seleciona de `start` a `end` (inclusivos, qualquer ordem). Com
    /// `rectangle`, seleção em bloco. Aparece no próximo [`Term::frame`]
    /// como [`crate::CellFlags::SELECTED`].
    pub fn select(
        &mut self,
        start: GridPos,
        end: GridPos,
        rectangle: bool,
    ) -> Result<(), TermError> {
        let a = self.terminal.grid_ref(start.point())?;
        let b = self.terminal.grid_ref(end.point())?;
        let selection = Selection::new(a, b, rectangle);
        self.terminal.set_selection(Some(&selection))?;
        Ok(())
    }

    /// A posição de `at` (viewport) no conteúdo inteiro.
    #[must_use]
    pub fn screen_pos(&self, at: GridPos) -> ScreenPos {
        let top = self.scrollbar().map_or(0, |s| s.offset);
        let row = top.saturating_add(u64::from(at.row));
        ScreenPos::new(at.col, u32::try_from(row).unwrap_or(u32::MAX))
    }

    /// Seleciona de `start` a `end` (inclusivos, `start` antes), mesmo com
    /// uma ponta fora da viewport (arrastar rolando).
    pub fn select_screen(&mut self, start: ScreenPos, end: ScreenPos) -> Result<(), TermError> {
        let a = self.terminal.grid_ref(start.point())?;
        let b = self.terminal.grid_ref(end.point())?;
        let selection = Selection::new(a, b, false);
        self.terminal.set_selection(Some(&selection))?;
        Ok(())
    }

    /// Seleciona todo o conteúdo (histórico + tela).
    pub fn select_all(&mut self) -> Result<(), TermError> {
        let all = self.terminal.select_all()?;
        self.terminal.set_selection(all.as_ref())?;
        Ok(())
    }

    /// Limpa a seleção.
    pub fn clear_selection(&mut self) -> Result<(), TermError> {
        self.terminal.set_selection(None)?;
        Ok(())
    }

    /// Texto selecionado, pronto para a área de transferência; `None` sem
    /// seleção. Linhas quebradas pelo terminal (soft wrap) voltam a ser uma.
    pub fn selection_text(&self) -> Result<Option<String>, TermError> {
        let Some(selection) = self.terminal.selection()? else {
            return Ok(None);
        };
        let options = FormatterOptions::new()
            .with_format(Format::Plain)
            .with_unwrap(true)
            .with_trim(true)
            .with_selection(&selection);
        format(&self.terminal, options).map(Some)
    }
}
