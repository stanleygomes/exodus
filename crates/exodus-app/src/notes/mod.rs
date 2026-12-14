//! Notas globais (DESIGN.md § Notas): arquivos `.md` em
//! `~/.config/exodus/notes/`, com a lógica em `exodus_core::notes`. O
//! painel direito mostra só a lista, no jeito do Apple Notes; a nota abre
//! numa aba no centro (a aba de editor em modo nota, `crate::editor::note`).
//!
//! - [`state`]: a lista sem GPUI (busca, criar, apagar, o que muda no
//!   disco). Testada em pasta temporária.
//! - [`dates`]: seções por data e a data no fuso local.
//! - [`watch`]: vigia a pasta (`notify`).
//! - `view`, `list`: a vista GPUI ([`NotesView`]), criada só no primeiro
//!   uso do painel.

pub mod dates;
pub mod index;
mod list;
pub mod state;
pub(crate) mod style;
mod view;
pub mod watch;

pub use view::{NotesEvent, NotesView};

#[cfg(test)]
mod tests;
