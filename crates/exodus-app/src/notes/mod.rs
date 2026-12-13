//! Notas globais no painel direito (DESIGN.md § Notas): arquivos `.md` em
//! `~/.config/exodus/notes/`, com a lógica em `exodus_core::notes`.
//!
//! - [`state`]: a camada do app sem GPUI (lista, busca, nota aberta,
//!   autosave, recarga externa e conflito). Testada em pasta temporária.
//! - [`markdown`]: realce leve no editor (sem esconder a sintaxe).
//! - [`preview`]: Markdown → blocos (`pulldown-cmark`); `preview_view`
//!   desenha.
//! - [`watch`]: vigia a pasta (`notify`).
//! - `view`, `list`, `page`: a vista GPUI ([`NotesView`]), criada só no
//!   primeiro uso do painel.

pub mod index;
mod list;
pub mod markdown;
mod page;
pub mod preview;
mod preview_view;
pub mod state;
pub(crate) mod style;
mod view;
pub mod watch;

pub use view::NotesView;

#[cfg(test)]
mod tests;
