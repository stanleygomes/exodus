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

mod actions;
pub mod changes;
pub mod compare;
mod diff_pane;
mod diff_rows;
pub mod file;
mod find_bar;
mod find_bar_view;
mod format;
mod header;
pub mod image;
pub mod keys;
pub mod lang;
pub mod markdown;
pub mod on_save;
pub mod path_link;
mod render;
pub mod saved;
mod status;
pub mod style;
pub mod syntax;
pub mod tab;
pub mod url_link;
