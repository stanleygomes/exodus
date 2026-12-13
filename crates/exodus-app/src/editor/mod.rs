//! Editor de arquivos em abas (PLAN §7.7, M12). Nada daqui roda na
//! abertura do app: a aba de editor restaurada só lê o arquivo quando é
//! focada, e cada gramática do tree-sitter só nasce com o primeiro
//! arquivo da linguagem.
//!
//! - [`lang`]: linguagem pelo nome (ícone, comentário, recuo).
//! - [`syntax`]: realce com tree-sitter.
//! - [`file`]: ler e gravar (binário, grande, mudança de fora).
//! - [`path_link`]: caminhos `arq:linha:col` nas linhas do terminal.
//! - [`saved`]: a lista das abas, restaurada sem ler os arquivos.

pub mod file;
pub mod lang;
pub mod path_link;
pub mod saved;
pub mod syntax;
