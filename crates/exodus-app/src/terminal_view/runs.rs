//! Uma linha da grade → células com glifo + sublinhados + trechos de fundo.
//!
//! Fundos iguais e vizinhos viram um retângulo só; espaços não geram glifo.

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

/// Célula com algo a desenhar (vazias ficam de fora).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaintCell {
    /// Coluna.
    pub col: u16,
    /// Primeiro caractere.
    pub ch: char,
    /// Grafema inteiro quando é um cluster (senão `None`).
    pub cluster: Option<String>,
    /// Estilo.
    pub style: TextStyle,
}

/// Sublinhado ou tachado: `len` colunas a partir de `col`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecoRun {
    /// Primeira coluna.
    pub col: u16,
    /// Quantas colunas.
    pub len: u16,
    /// Cor.
    pub color: Rgb,
    /// `true` = tachado; `false` = sublinhado.
    pub strike: bool,
}

/// Uma linha da grade pronta para desenhar, uma entrada por coluna útil.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RowText {
    /// Células com glifo (espaços e vazias não entram).
    pub cells: Vec<PaintCell>,
    /// Sublinhados e tachados.
    pub decos: Vec<DecoRun>,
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
        self.cells.clear();
        self.decos.clear();
        self.bgs.clear();
        for (col, cell) in row.cells().iter().enumerate() {
            let col = u16::try_from(col).unwrap_or(u16::MAX);
            let f = cell.flags;
            let style = style_of(cell.fg, cell.bg, f);
            let blank = f.contains(CellFlags::SPACER)
                || f.contains(CellFlags::INVISIBLE)
                || cell.ch == '\0'
                || cell.ch == ' ';
            if !blank {
                self.cells.push(PaintCell {
                    col,
                    ch: cell.ch,
                    cluster: cell.is_cluster().then(|| row.cluster(cell).to_owned()),
                    style,
                });
            }
            if style.underline {
                self.push_deco(col, style.fg, false);
            }
            if style.strike {
                self.push_deco(col, style.fg, true);
            }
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

    fn push_deco(&mut self, col: u16, color: Rgb, strike: bool) {
        match self.decos.iter_mut().rev().find(|d| d.strike == strike) {
            Some(d) if d.color == color && d.col + d.len == col => d.len += 1,
            _ => self.decos.push(DecoRun {
                col,
                len: 1,
                color,
                strike,
            }),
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
    fn so_celulas_com_glifo_e_estilo_por_celula() {
        let r = row_of(b"ab \x1b[1mcd\x1b[0m", None);
        let seen: Vec<(u16, char, bool)> = r
            .cells
            .iter()
            .map(|c| (c.col, c.ch, c.style.bold))
            .collect();
        assert_eq!(
            seen,
            vec![
                (0, 'a', false),
                (1, 'b', false),
                (3, 'c', true),
                (4, 'd', true)
            ]
        );
        assert!(r.bgs.is_empty() && r.decos.is_empty());
    }

    #[test]
    fn sublinhado_vira_um_trecho_inclusive_no_espaco() {
        let r = row_of(b"\x1b[4mab \x1b[0m\x1b[9mx", None);
        let spans: Vec<(u16, u16, bool)> =
            r.decos.iter().map(|d| (d.col, d.len, d.strike)).collect();
        assert_eq!(spans, vec![(0, 3, false), (3, 1, true)]);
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
        assert_eq!(
            r.cells.iter().map(|c| (c.col, c.ch)).collect::<Vec<_>>(),
            vec![(0, 'a'), (1, '中'), (3, 'b')]
        );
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
