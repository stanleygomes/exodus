//! Seleção com o mouse: arrastar (célula), duplo clique (palavra) e
//! triplo clique (linha). Coordenadas da viewport; o `Term` guarda a
//! seleção presa ao conteúdo.

use exodus_term::GridPos;

/// Unidade da seleção, pelo número de cliques.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// Célula a célula (arrastar).
    Cell,
    /// Palavra (duplo clique).
    Word,
    /// Linha inteira (triplo clique).
    Line,
}

impl Unit {
    /// 1 clique = célula, 2 = palavra, 3+ = linha.
    #[must_use]
    pub const fn from_clicks(clicks: usize) -> Self {
        match clicks {
            0 | 1 => Self::Cell,
            2 => Self::Word,
            _ => Self::Line,
        }
    }
}

/// Uma seleção em andamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drag {
    unit: Unit,
    /// Começo e fim da unidade sob o clique inicial.
    anchor: (GridPos, GridPos),
    /// O mouse já saiu da célula do clique (um clique simples não seleciona).
    pub moved: bool,
}

/// Marca a coluna do espaçador de um caractere largo nas linhas do cache
/// (um não-caractere do Unicode: nunca aparece em texto). Conta como parte
/// da palavra do caractere largo.
pub const WIDE_SPACER: char = '\u{FDD0}';

/// Separadores de palavra além de espaço.
const DELIMITERS: &str = "\"'`()[]{}<>|│,;";

fn is_word(c: char) -> bool {
    !c.is_whitespace() && c != '\0' && !DELIMITERS.contains(c)
}

/// Começo e fim (inclusivos) da palavra em `col`. Fora de palavra, só a
/// própria célula.
#[must_use]
pub fn word_bounds(row: &[char], col: u16) -> (u16, u16) {
    let i = usize::from(col);
    if !row.get(i).copied().is_some_and(is_word) {
        return (col, col);
    }
    let start = row[..i]
        .iter()
        .rposition(|&c| !is_word(c))
        .map_or(0, |p| p + 1);
    let end = row[i..]
        .iter()
        .position(|&c| !is_word(c))
        .map_or(row.len() - 1, |p| i + p - 1);
    let to_u16 = |v: usize| u16::try_from(v).unwrap_or(u16::MAX);
    (to_u16(start), to_u16(end))
}

impl Drag {
    /// Começa no clique `at`; `row` = caracteres da linha clicada.
    #[must_use]
    pub fn start(unit: Unit, at: GridPos, row: &[char], cols: u16) -> Self {
        let anchor = unit_bounds(unit, at, row, cols);
        Self {
            unit,
            anchor,
            moved: unit != Unit::Cell,
        }
    }

    /// Unidade.
    #[must_use]
    pub const fn unit(&self) -> Unit {
        self.unit
    }

    /// Seleção (início, fim) com o mouse em `to`; `row` = linha de `to`.
    #[must_use]
    pub fn extend(&self, to: GridPos, row: &[char], cols: u16) -> (GridPos, GridPos) {
        let (a0, a1) = self.anchor;
        let (t0, t1) = unit_bounds(self.unit, to, row, cols);
        if before(to, a0) {
            (t0, a1)
        } else {
            (a0, t1.max_pos(a1))
        }
    }
}

fn unit_bounds(unit: Unit, at: GridPos, row: &[char], cols: u16) -> (GridPos, GridPos) {
    match unit {
        Unit::Cell => (at, at),
        Unit::Word => {
            let (s, e) = word_bounds(row, at.col);
            (GridPos::new(s, at.row), GridPos::new(e, at.row))
        }
        Unit::Line => (
            GridPos::new(0, at.row),
            GridPos::new(cols.saturating_sub(1), at.row),
        ),
    }
}

/// `a` vem antes de `b` na ordem de leitura.
#[must_use]
pub fn before(a: GridPos, b: GridPos) -> bool {
    (a.row, a.col) < (b.row, b.col)
}

trait MaxPos {
    fn max_pos(self, other: Self) -> Self;
}

impl MaxPos for GridPos {
    fn max_pos(self, other: Self) -> Self {
        if before(self, other) { other } else { self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn palavra_sob_o_clique() {
        let row = chars("ls -la /tmp/x (oi)");
        assert_eq!(word_bounds(&row, 0), (0, 1));
        assert_eq!(word_bounds(&row, 4), (3, 5));
        assert_eq!(word_bounds(&row, 9), (7, 12));
        assert_eq!(word_bounds(&row, 2), (2, 2));
        assert_eq!(word_bounds(&row, 15), (15, 16));
        assert_eq!(word_bounds(&row, 99), (99, 99));
    }

    #[test]
    fn espacador_de_caractere_largo_nao_separa_palavra() {
        let s = WIDE_SPACER;
        let row = vec!['中', s, '文', s, ' ', 'a', 'b'];
        assert_eq!(word_bounds(&row, 0), (0, 3));
        assert_eq!(word_bounds(&row, 1), (0, 3));
        assert_eq!(word_bounds(&row, 3), (0, 3));
        assert_eq!(word_bounds(&row, 5), (5, 6));
    }

    #[test]
    fn cliques_viram_unidade() {
        assert_eq!(Unit::from_clicks(1), Unit::Cell);
        assert_eq!(Unit::from_clicks(2), Unit::Word);
        assert_eq!(Unit::from_clicks(5), Unit::Line);
    }

    #[test]
    fn arrastar_para_tras_e_para_frente() {
        let row = chars("abc def ghi");
        let d = Drag::start(Unit::Cell, GridPos::new(4, 1), &row, 11);
        assert!(!d.moved);
        assert_eq!(
            d.extend(GridPos::new(2, 0), &row, 11),
            (GridPos::new(2, 0), GridPos::new(4, 1))
        );
        let w = Drag::start(Unit::Word, GridPos::new(5, 0), &row, 11);
        assert!(w.moved);
        assert_eq!(
            w.extend(GridPos::new(9, 0), &row, 11),
            (GridPos::new(4, 0), GridPos::new(10, 0))
        );
        assert_eq!(
            w.extend(GridPos::new(1, 0), &row, 11),
            (GridPos::new(0, 0), GridPos::new(6, 0))
        );
        let l = Drag::start(Unit::Line, GridPos::new(3, 2), &row, 11);
        assert_eq!(
            l.extend(GridPos::new(0, 4), &row, 11),
            (GridPos::new(0, 2), GridPos::new(10, 4))
        );
    }
}
