//! Editor de arquivos em abas (PLAN §7.7, M12). Nada daqui roda na
//! abertura do app: a aba de editor restaurada só lê o arquivo quando é
//! focada, e cada gramática do tree-sitter só nasce com o primeiro
//! arquivo da linguagem.
//!
//! - [`lang`]: linguagem pelo nome (ícone, comentário, recuo).
//! - [`syntax`]: realce com tree-sitter.

pub mod lang;
pub mod syntax;
