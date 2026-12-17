//! Motor de terminal do Exodus: API segura sobre a libghostty-vt.
//!
//! Sem UI e sem GPU. Fluxo com o Rex:
//!
//! 1. [`Term::new`] com o tamanho da aba.
//! 2. [`Term::restore_snapshot`] com os bytes `GHOSTSNP` do início do data
//!    stream.
//! 3. [`Term::feed`] com cada pedaço de VT cru que chegar; [`Term::resize`]
//!    e [`Term::set_theme`] quando o Rex mandar `resize`/`theme`.
//! 4. A cada quadro, [`Term::frame`]: a viewport com as linhas sujas
//!    marcadas.
//!
//! `Term` é `!Send`: vive na thread da UI.

mod color;
mod contrast;
mod grid;
mod links;
mod render;
mod search;
mod selection;
mod term;

pub use color::{Rgb, Theme};
pub use grid::{Cell, CellFlags, Cursor, CursorShape, Frame, Row};
pub use search::{SearchMatch, SearchOptions, SearchPos, SearchProgress};
pub use selection::{GridPos, ScreenPos};
pub use term::{Scrollbar, Term, TermEvent};

/// Erros do motor de terminal.
#[derive(Debug, thiserror::Error)]
pub enum TermError {
    /// A libghostty-vt recusou a operação (inclui snapshot inválido).
    #[error("libghostty-vt: {0}")]
    Ghostty(#[from] ghostty_vt::error::Error),
    /// O snapshot terminou sem produzir um terminal.
    #[error("snapshot não produziu terminal")]
    Snapshot,
    /// O texto da tela não é UTF-8 válido.
    #[error("texto da tela não é UTF-8: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}
