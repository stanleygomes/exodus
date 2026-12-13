//! Aplica os eventos do data stream ao `Term`, na ordem do stream.

use exodus_proto::DataEvent;
use exodus_term::{Term, TermError};

use super::theme::to_term_theme;

/// O que um evento fez no terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    /// Bytes de VT alimentados.
    Output,
    /// Snapshot restaurado (estado inteiro trocado).
    Snapshot,
    /// O tamanho do PTY mudou para `cols x rows`.
    Size {
        /// Colunas.
        cols: u16,
        /// Linhas.
        rows: u16,
    },
    /// Tema novo aplicado.
    Theme,
    /// O programa do terminal saiu.
    Exit(i32),
    /// O stream perdeu o fio (mensagem ilegível): reabra o stream.
    Resync,
}

/// Aplica um evento. `Size`/`Theme` mudam o terminal antes dos bytes que
/// vêm depois deles (o stream já chega cortado nas fronteiras).
pub fn apply(term: &mut Term, event: DataEvent) -> Result<Applied, TermError> {
    Ok(match event {
        DataEvent::Output(bytes) => {
            term.feed(&bytes);
            Applied::Output
        }
        DataEvent::Snapshot(bytes) => {
            term.restore_snapshot(&bytes)?;
            Applied::Snapshot
        }
        DataEvent::Size { cols, rows } => {
            term.resize(cols, rows)?;
            Applied::Size { cols, rows }
        }
        DataEvent::Theme(theme) => {
            term.set_theme(to_term_theme(&theme))?;
            Applied::Theme
        }
        DataEvent::Exit { exit_code } => Applied::Exit(exit_code),
        DataEvent::Resync { message_type } => {
            tracing::warn!(%message_type, "mensagem do stream ilegível: reabrindo");
            Applied::Resync
        }
    })
}
