//! O que está sob o mouse para o Ctrl+clique (dono, 2026-12-17): o link
//! OSC 8 que o programa marcou, ou o link/caminho escrito no texto. O
//! texto é a linha lógica: as linhas que o terminal quebrou (soft wrap)
//! voltam a ser uma, então um link comprido que ocupa várias linhas da
//! tela é um link só.

use std::ops::Range;

use exodus_term::GridPos;

use super::TerminalView;
use crate::editor::path_link::{self, PathHit};
use crate::editor::url_link::{self, UrlHit};

/// Máximo de linhas da tela juntadas numa linha lógica (para cada lado).
const MAX_WRAPPED: u16 = 32;

/// O que está sob o mouse: caminho ou link.
#[derive(Debug, Clone)]
pub(super) enum Hit {
    Path(PathHit),
    Url(UrlHit),
}

/// Trechos sublinhados: (linha da tela, colunas).
pub(super) type Spans = Vec<(u16, Range<usize>)>;

/// Linhas da tela juntadas: o texto e onde cada linha começa nele.
#[derive(Debug, Default, PartialEq, Eq)]
struct Line {
    top: u16,
    chars: Vec<char>,
    starts: Vec<usize>,
}

impl Line {
    fn join(top: u16, rows: Vec<Vec<char>>) -> Self {
        let mut line = Self {
            top,
            ..Self::default()
        };
        for row in rows {
            line.starts.push(line.chars.len());
            line.chars.extend(row);
        }
        line
    }

    /// Posição no texto da célula `(row, col)`.
    fn offset(&self, row: u16, col: usize) -> Option<usize> {
        let i = usize::from(row.checked_sub(self.top)?);
        Some(self.starts.get(i)? + col)
    }

    /// O trecho `range` do texto, quebrado nas linhas da tela.
    fn spans(&self, range: &Range<usize>) -> Spans {
        let mut out = Spans::new();
        for (i, &start) in self.starts.iter().enumerate() {
            let end = self.starts.get(i + 1).copied().unwrap_or(self.chars.len());
            let (a, b) = (range.start.max(start), range.end.min(end));
            if a < b {
                let row = self.top + u16::try_from(i).unwrap_or(u16::MAX);
                out.push((row, a - start..b - start));
            }
        }
        out
    }
}

impl TerminalView {
    /// O link ou caminho na célula, com os trechos a sublinhar.
    pub(super) fn hit_at(&self, at: GridPos) -> Option<(Spans, Hit)> {
        if let Some(url) = self.marked_link_at(at) {
            return Some(self.osc8_hit(at, url));
        }
        let line = self.logical_line(at.row);
        let col = line.offset(at.row, usize::from(at.col))?;
        let hit = url_link::find_at(&line.chars, col)
            .map(Hit::Url)
            .or_else(|| path_link::find_at(&line.chars, col).map(Hit::Path))?;
        let cols = match &hit {
            Hit::Url(h) => &h.cols,
            Hit::Path(h) => &h.cols,
        };
        Some((line.spans(cols), hit))
    }

    /// O link OSC 8 da célula, se for de um esquema que abre
    /// ([`url_link::may_open`]); os outros são texto comum.
    pub(super) fn marked_link_at(&self, at: GridPos) -> Option<String> {
        self.term
            .hyperlink_at(at)
            .filter(|url| url_link::may_open(url))
    }

    /// Link OSC 8: sublinha as células vizinhas com o mesmo endereço.
    fn osc8_hit(&self, at: GridPos, url: String) -> (Spans, Hit) {
        let width = self.term.size().map_or(at.col + 1, |s| s.0);
        let same =
            |col: u16| self.term.hyperlink_at(GridPos::new(col, at.row)) == Some(url.clone());
        let mut start = at.col;
        while start > 0 && same(start - 1) {
            start -= 1;
        }
        let mut end = at.col + 1;
        while end < width && same(end) {
            end += 1;
        }
        let cols = usize::from(start)..usize::from(end);
        let spans = vec![(at.row, cols.clone())];
        (spans, Hit::Url(UrlHit { cols, url }))
    }

    /// A linha lógica que passa pela linha `row` da tela.
    fn logical_line(&self, row: u16) -> Line {
        let (_, rows) = self.term.size().unwrap_or((0, row + 1));
        let mut top = row;
        while top > 0 && row - top < MAX_WRAPPED && self.term.row_wraps(top - 1) {
            top -= 1;
        }
        let mut bottom = row;
        while bottom + 1 < rows && bottom - row < MAX_WRAPPED && self.term.row_wraps(bottom) {
            bottom += 1;
        }
        let chars = (top..=bottom).map(|r| self.row_chars(r)).collect();
        Line::join(top, chars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn link_quebrado_em_tres_linhas_vira_um_so() {
        let line = Line::join(
            4,
            vec![
                chars("veja https://ex"),
                chars("emplo.dev/a?b=1"),
                chars("&c=2 fim"),
            ],
        );
        let col = line.offset(5, 3).unwrap();
        let hit = url_link::find_at(&line.chars, col).unwrap();
        assert_eq!(hit.url, "https://exemplo.dev/a?b=1&c=2");
        assert_eq!(
            line.spans(&hit.cols),
            vec![(4, 5..15), (5, 0..15), (6, 0..4)]
        );
    }

    #[test]
    fn linha_fora_da_linha_logica_nao_tem_posicao() {
        let line = Line::join(2, vec![chars("ab"), chars("cd")]);
        assert_eq!(line.offset(1, 0), None);
        assert_eq!(line.offset(3, 1), Some(3));
        assert_eq!(line.offset(4, 0), None);
    }
}
