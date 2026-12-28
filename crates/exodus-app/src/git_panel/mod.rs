//! Aba Git do painel direito (DESIGN.md § Git): só git local, no nível do
//! "Source Control" do VS Code, sobre o motor `exodus_core::git`.
//!
//! Sem GPUI (testado contra repositórios temporários):
//! - [`target`]: qual repositório (pasta da aba focada, subindo até o
//!   `.git`; host remoto = "em breve").
//! - [`groups`]: status → Conflitos / Staged / Alterações / Não rastreados.
//! - [`diff_model`] + [`words`]: o diff na ordem da tela (unificado ou
//!   lado a lado), a seleção de linhas e as palavras alteradas.
//! - [`ops`]: cada mudança como dado ([`ops::Op`]) e quem executa.
//! - [`snapshot`]: a releitura (status + o que a tela mostra).
//! - [`history`], [`branches`], [`message`], [`human`]: histórico
//!   paginado, busca de branches, contador de 72 e erros em português.
//! - [`watch`]: `notify` no `index`/`HEAD` da pasta do git.
//!
//! A vista ([`GitView`]) nasce só quando a aba Git aparece pela primeira
//! vez; todo git roda numa thread de fundo (`tasks.rs`) e a resposta de
//! um repositório anterior é descartada.

mod avatar;
pub mod branches;
mod branches_view;
mod changes_view;
mod commit_view;
mod conflict_view;
mod detail_view;
pub mod diff_model;
pub mod diff_pane;
mod diff_rows;
mod diff_view;
mod entry_row;
pub mod groups;
mod header;
pub mod history;
mod history_view;
pub mod human;
mod list;
mod list_filter;
mod list_keys;
pub mod list_menu;
mod list_tree;
pub mod message;
pub mod ops;
mod render;
pub mod snapshot;
mod stash_view;
pub mod target;
mod tasks;
pub(crate) mod ui;
mod view;
pub mod watch;
pub mod words;

pub use diff_pane::DiffPane;
pub use target::GitTarget;
pub use view::GitView;

#[cfg(test)]
mod tests;
