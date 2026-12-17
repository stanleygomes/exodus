//! O que a tela sabe sobre links (dono, 2026-12-17): linha quebrada pelo
//! terminal (soft wrap), para achar um link que passa de uma linha para a
//! outra, e o link OSC 8 de uma célula (o programa diz o endereço, o texto
//! pode ser outro).

use crate::Term;
use crate::selection::GridPos;

/// Maior link OSC 8 aceito (a especificação fala em 2083 bytes; folga).
const MAX_URI: usize = 8 * 1024;

impl Term {
    /// `true` se a linha `row` da tela continua na de baixo (o texto passou
    /// da largura e o terminal quebrou, sem `\n`).
    #[must_use]
    pub fn row_wraps(&self, row: u16) -> bool {
        let at = GridPos::new(0, row).point();
        self.terminal
            .grid_ref(at)
            .and_then(|g| g.row())
            .and_then(ghostty_vt::screen::Row::is_wrapped)
            .unwrap_or(false)
    }

    /// O link OSC 8 da célula, se o programa marcou um.
    #[must_use]
    pub fn hyperlink_at(&self, at: GridPos) -> Option<String> {
        let grid = self.terminal.grid_ref(at.point()).ok()?;
        let mut buf = vec![0u8; 512];
        let len = match grid.hyperlink_uri(&mut buf) {
            Ok(len) => len,
            Err(ghostty_vt::error::Error::OutOfSpace { required }) if required <= MAX_URI => {
                buf.resize(required, 0);
                grid.hyperlink_uri(&mut buf).ok()?
            }
            Err(_) => return None,
        };
        buf.truncate(len);
        (len > 0).then(|| String::from_utf8(buf).ok()).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linha_quebrada_continua_na_de_baixo() {
        let mut t = Term::new(10, 4, 0).unwrap();
        t.feed(b"0123456789abc\r\nxy");
        assert!(t.row_wraps(0));
        assert!(!t.row_wraps(1));
        assert!(!t.row_wraps(2));
    }

    #[test]
    fn le_o_link_osc8_da_celula() {
        let mut t = Term::new(40, 4, 0).unwrap();
        t.feed(b"ver \x1b]8;;https://exemplo.dev/a\x1b\\aqui\x1b]8;;\x1b\\ fim");
        assert_eq!(
            t.hyperlink_at(GridPos::new(5, 0)).as_deref(),
            Some("https://exemplo.dev/a")
        );
        assert_eq!(t.hyperlink_at(GridPos::new(1, 0)), None);
        assert_eq!(t.hyperlink_at(GridPos::new(9, 0)), None);
    }
}
