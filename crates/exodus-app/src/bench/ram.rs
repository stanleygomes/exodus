//! RAM com 20 abas: `Term` com a grade ultrawide e um histórico realista
//! cada, no mesmo processo da janela, e a diferença de RSS. Duas medidas:
//! como o app faz (só as [`MAX_LIVE_TERMINALS`] mais recentes ficam vivas;
//! as outras voltam com snapshot) e o pior caso, com as 20 vivas.

use exodus_term::Term;

use super::proc::rss_mb;
use crate::app::live::MAX_LIVE_TERMINALS;

/// Abas simuladas.
pub const TABS: usize = 20;
/// Linhas de histórico por aba (colorido, ~100 colunas).
const LINES: usize = 10_000;
/// Mesmo teto de histórico da vista (bytes).
const SCROLLBACK: usize = 10 * 1024 * 1024;

/// RSS antes/depois.
#[derive(Debug, Clone, Copy)]
pub struct RamResult {
    /// RSS do app antes de criar os terminais (MB).
    pub before: f64,
    /// RSS com as abas vivas que o app mantém (MB).
    pub app: f64,
    /// RSS com os 20 terminais vivos (MB).
    pub after: f64,
}

fn history() -> Vec<u8> {
    let mut out = Vec::with_capacity(LINES * 140);
    for i in 0..LINES {
        let line = format!(
            "\x1b[38;5;{}m{i:06}\x1b[0m cargo build \x1b[1;32mOk\x1b[0m src/modulo_{}/arquivo.rs:{}:{} \
             aviso: variavel `x_{i}` sem uso\r\n",
            i % 256,
            i % 97,
            i % 400,
            i % 80,
        );
        out.extend_from_slice(line.as_bytes());
    }
    out
}

/// Cria e enche os terminais na thread da UI; devolve o RSS.
#[must_use]
pub fn measure(cols: u16, rows: u16) -> Option<RamResult> {
    let data = history();
    let before = rss_mb()?;
    let mut terms = Vec::with_capacity(TABS);
    let mut app = before;
    for i in 0..TABS {
        if i == MAX_LIVE_TERMINALS.min(TABS) {
            app = rss_mb()?;
        }
        terms.push(filled(cols, rows, &data)?);
    }
    let after = rss_mb()?;
    drop(terms);
    Some(RamResult { before, app, after })
}

/// Um terminal com o histórico aplicado e um quadro lido.
fn filled(cols: u16, rows: u16, data: &[u8]) -> Option<Term> {
    let mut term = Term::new(cols, rows, SCROLLBACK).ok()?;
    for chunk in data.chunks(64 * 1024) {
        term.feed(chunk);
    }
    term.frame().ok()?;
    Some(term)
}
