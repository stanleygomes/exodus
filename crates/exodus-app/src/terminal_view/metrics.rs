//! Medidas da célula e conta pixel ↔ grade.

use exodus_term::GridPos;

/// Respiro interno do terminal (DESIGN.md: ~12 px).
pub const PADDING: f32 = 12.0;
/// Menor grade que pedimos ao servidor.
pub const MIN_COLS: u16 = 2;
/// Menor número de linhas.
pub const MIN_ROWS: u16 = 1;

/// Tamanho de uma célula, em pixels lógicos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellSize {
    /// Largura (avanço de um caractere da fonte mono).
    pub width: f32,
    /// Altura da linha.
    pub height: f32,
}

impl CellSize {
    /// Quantas colunas e linhas cabem em `width x height` (área do
    /// terminal, sem o respiro).
    #[must_use]
    pub fn grid_for(self, width: f32, height: f32) -> (u16, u16) {
        let fit = |avail: f32, cell: f32, min: u16| {
            if cell <= 0.0 || !avail.is_finite() {
                return min;
            }
            let n = (avail / cell).floor().clamp(0.0, f32::from(u16::MAX));
            // `n` já está em 0..=u16::MAX.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = n as u16;
            n.max(min)
        };
        (
            fit(width, self.width, MIN_COLS),
            fit(height, self.height, MIN_ROWS),
        )
    }

    /// Célula sob o ponto `(x, y)` relativo ao canto da grade, presa dentro
    /// de `cols x rows`.
    #[must_use]
    pub fn cell_at(self, x: f32, y: f32, cols: u16, rows: u16) -> GridPos {
        let clamp = |v: f32, cell: f32, n: u16| {
            if cell <= 0.0 || n == 0 || !v.is_finite() {
                return 0;
            }
            let i = (v / cell).floor().clamp(0.0, f32::from(n - 1));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let i = i as u16;
            i
        };
        GridPos::new(clamp(x, self.width, cols), clamp(y, self.height, rows))
    }

    /// Tamanho da célula em pixels físicos inteiros (para o `resize`).
    #[must_use]
    pub fn device_px(self, scale: f32) -> (u16, u16) {
        let px = |v: f32| {
            let v = (v * scale).round().clamp(1.0, f32::from(u16::MAX));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = v as u16;
            v
        };
        (px(self.width), px(self.height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: CellSize = CellSize {
        width: 8.0,
        height: 17.0,
    };

    #[test]
    fn grade_cabe_na_area() {
        assert_eq!(CELL.grid_for(800.0, 340.0), (100, 20));
        assert_eq!(CELL.grid_for(807.9, 356.9), (100, 20));
        assert_eq!(CELL.grid_for(0.0, 0.0), (MIN_COLS, MIN_ROWS));
        assert_eq!(CELL.grid_for(-5.0, f32::NAN), (MIN_COLS, MIN_ROWS));
        let zero = CellSize {
            width: 0.0,
            height: 0.0,
        };
        assert_eq!(zero.grid_for(100.0, 100.0), (MIN_COLS, MIN_ROWS));
    }

    #[test]
    fn ponto_vira_celula_presa_na_grade() {
        assert_eq!(CELL.cell_at(0.0, 0.0, 80, 24), GridPos::new(0, 0));
        assert_eq!(CELL.cell_at(17.0, 35.0, 80, 24), GridPos::new(2, 2));
        assert_eq!(CELL.cell_at(-4.0, 9999.0, 80, 24), GridPos::new(0, 23));
        assert_eq!(CELL.cell_at(9999.0, 0.0, 80, 24), GridPos::new(79, 0));
        assert_eq!(CELL.device_px(2.0), (16, 34));
    }
}
