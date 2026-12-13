//! Motor de terminal do Exodus: API segura sobre a libghostty-vt.
//!
//! Sem UI e sem GPU. Por enquanto só prova que a libghostty-vt compila
//! (Zig) e roda; a API de verdade entra no marco M1.

use ghostty_vt::fmt::{Format, Formatter, FormatterOptions};
use ghostty_vt::{Terminal, TerminalOptions};

/// Erros do motor de terminal.
#[derive(Debug, thiserror::Error)]
pub enum TermError {
    /// A libghostty-vt recusou a operação.
    #[error("libghostty-vt: {0}")]
    Ghostty(#[from] ghostty_vt::error::Error),
    /// O texto da tela não é UTF-8 válido.
    #[error("texto da tela não é UTF-8: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}

/// Cria um terminal 80x24, escreve `hello` e devolve o texto da tela.
///
/// Fumaça do M0: garante que a libghostty-vt está linkada e funcionando.
pub fn hello_screen() -> Result<String, TermError> {
    let mut terminal = Terminal::new(TerminalOptions {
        cols: 80,
        rows: 24,
        ..Default::default()
    })?;
    terminal.vt_write(b"hello");
    let options = FormatterOptions::new()
        .with_format(Format::Plain)
        .with_trim(true);
    let mut formatter = Formatter::new(&terminal, options)?;
    let mut out = Vec::new();
    formatter.format_to(&mut out)?;
    Ok(String::from_utf8(out)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_aparece_na_tela() {
        let text = hello_screen().unwrap();
        assert_eq!(text.trim(), "hello");
    }
}
