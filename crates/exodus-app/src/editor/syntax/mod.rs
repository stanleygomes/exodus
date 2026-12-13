//! Realce de sintaxe com tree-sitter (PLAN §7.7), sem GPUI:
//!
//! - [`grammar`]: as gramáticas, cada uma carregada só quando o primeiro
//!   arquivo da linguagem abre ([`grammar::registry`]).
//! - [`kind`]: captura → tipo de token → cor do tema do terminal.
//! - [`highlighter`]: o [`Highlighter`](crate::text_edit::highlight::Highlighter)
//!   incremental (reparse por edição, consulta só nas linhas visíveis).

pub mod grammar;
pub mod highlighter;
pub mod kind;

pub use highlighter::TreeSitter;
pub use kind::{SyntaxTheme, TokenKind};

use super::lang::Lang;
use crate::text_edit::buffer::Buffer;

/// Realce para `lang` (carrega a gramática se ainda não estava).
#[must_use]
pub fn for_lang(lang: Lang, theme: SyntaxTheme) -> Option<TreeSitter> {
    TreeSitter::new(grammar::registry().get(lang)?, theme)
}

/// Realce para `lang` já com o primeiro parse de `buffer` (para rodar
/// numa tarefa de fundo: a gramática e a consulta compilam aqui).
#[must_use]
pub fn prepared(lang: Lang, theme: SyntaxTheme, buffer: &Buffer) -> Option<TreeSitter> {
    let mut ts = for_lang(lang, theme)?;
    ts.prime(buffer);
    Some(ts)
}

#[cfg(test)]
mod tests;
