//! Uma linha da grade → texto + trechos de estilo + trechos de fundo.
//!
//! Células vizinhas com o mesmo estilo viram um trecho só (menos `TextRun`
//! para o GPUI moldar) e fundos iguais viram um retângulo só.

use exodus_term::{CellFlags, Rgb, Row};

/// Estilo do texto de um trecho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    /// Cor do texto (tênue já misturado).
    pub fg: Rgb,
    /// Negrito.
    pub bold: bool,
    /// Itálico.
    pub italic: bool,
    /// Sublinhado.
    pub underline: bool,
    /// Tachado.
    pub strike: bool,
}

/// Trecho de fundo: `len` colunas a partir de `col`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BgRun {
    /// Primeira coluna.
    pub col: u16,
    /// Quantas colunas.
    pub len: u16,
    /// Cor.
    pub color: Rgb,
}

/// Linha pronta para moldar: um caractere (ou grafema) por coluna.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowText {
    /// Texto; célula vazia ou metade de caractere largo = espaço.
    pub text: String,
    /// (bytes, estilo), cobrindo `text` inteiro.
    pub runs: Vec<(usize, TextStyle)>,
    /// Fundos diferentes do padrão.
    pub bgs: Vec<BgRun>,
}

/// Cores que a linha precisa saber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Fundo da seleção.
    pub selection: Rgb,
}

impl RowText {
    /// Refaz a partir de `row`, reaproveitando os buffers.
    pub fn rebuild(&mut self, row: &Row, palette: Palette) {
        self.text.clear();
        self.runs.clear();
        self.bgs.clear();
        for (col, cell) in row.cells().iter().enumerate() {
            let col = u16::try_from(col).unwrap_or(u16::MAX);
            let start = self.text.len();
            let f = cell.flags;
            if f.contains(CellFlags::SPACER) || f.contains(CellFlags::INVISIBLE) {
                self.text.push(' ');
            } else if cell.is_cluster() {
                self.text.push_str(row.cluster(cell));
            } else {
                self.text.push(if cell.ch == '\0' { ' ' } else { cell.ch });
            }
            self.push_run(self.text.len() - start, style_of(cell.fg, cell.bg, f));
            let bg = if f.contains(CellFlags::SELECTED) {
                Some(palette.selection)
            } else {
                (!f.contains(CellFlags::DEFAULT_BG)).then_some(cell.bg)
            };
            if let Some(color) = bg {
                self.push_bg(col, color);
            }
        }
    }

    fn push_run(&mut self, len: usize, style: TextStyle) {
        match self.runs.last_mut() {
            Some((n, s)) if *s == style => *n += len,
            _ => self.runs.push((len, style)),
        }
    }

    fn push_bg(&mut self, col: u16, color: Rgb) {
        match self.bgs.last_mut() {
            Some(r) if r.color == color && r.col + r.len == col => r.len += 1,
            _ => self.bgs.push(BgRun { col, len: 1, color }),
        }
    }
}

fn style_of(fg: Rgb, bg: Rgb, f: CellFlags) -> TextStyle {
    let fg = if f.contains(CellFlags::FAINT) {
        mix(fg, bg)
    } else {
        fg
    };
    TextStyle {
        fg,
        bold: f.contains(CellFlags::BOLD),
        italic: f.contains(CellFlags::ITALIC),
        underline: f.contains(CellFlags::UNDERLINE),
        strike: f.contains(CellFlags::STRIKETHROUGH),
    }
}

/// Meio a meio (texto tênue).
fn mix(a: Rgb, b: Rgb) -> Rgb {
    let m = |x: u8, y: u8| u8::try_from((u16::from(x) + u16::from(y)) / 2).unwrap_or(x);
    Rgb::new(m(a.r, b.r), m(a.g, b.g), m(a.b, b.b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use exodus_term::{GridPos, Term};

    const PAL: Palette = Palette {
        selection: Rgb::new(1, 2, 3),
    };

    fn row_of(vt: &[u8], select: Option<(u16, u16)>) -> RowText {
        let mut t = Term::new(12, 2, 100_000).unwrap();
        t.feed(vt);
        if let Some((a, b)) = select {
            t.select(GridPos::new(a, 0), GridPos::new(b, 0), false)
                .unwrap();
        }
        let frame = t.frame().unwrap();
        let mut out = RowText::default();
        out.rebuild(&frame.rows()[0], PAL);
        out
    }

    #[test]
    fn junta_trechos_de_mesmo_estilo() {
        let r = row_of(b"ab\x1b[1mcd\x1b[0mef", None);
        assert_eq!(r.text.trim_end(), "abcdef");
        assert_eq!(r.text.chars().count(), 12);
        let lens: Vec<usize> = r.runs.iter().map(|(n, _)| *n).collect();
        assert_eq!(lens, vec![2, 2, 8]);
        assert!(r.runs[1].1.bold && !r.runs[0].1.bold);
        assert!(r.bgs.is_empty());
    }

    #[test]
    fn fundos_iguais_viram_um_retangulo() {
        let r = row_of(b"\x1b[41mabc\x1b[42mde\x1b[0mf", None);
        assert_eq!(r.bgs.len(), 2);
        assert_eq!((r.bgs[0].col, r.bgs[0].len), (0, 3));
        assert_eq!((r.bgs[1].col, r.bgs[1].len), (3, 2));
    }

    #[test]
    fn largo_ocupa_duas_colunas_e_selecao_pinta_fundo() {
        let r = row_of("a中b".as_bytes(), Some((0, 3)));
        // 'a', '中', espaço do espaçador, 'b': uma posição por coluna.
        assert!(r.text.starts_with("a中 b"));
        assert_eq!(
            r.bgs[0],
            BgRun {
                col: 0,
                len: 4,
                color: PAL.selection
            }
        );
    }
}
