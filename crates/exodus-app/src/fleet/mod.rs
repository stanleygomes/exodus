//! Várias máquinas (M8), sem GPUI: a lista de hosts do Rex principal (o
//! local, PLAN §7.4), a escolha do endereço de cada host remoto e o estado
//! da conexão. A casca (`app/fleet.rs`) roda isso no executor do GPUI; os
//! testes, com `block_on` contra servers isolados.
//!
//! - [`book`]: lista sincronizada (`hosts.list` / `hosts_changed`), quais
//!   conexões criar, edições com releitura no conflito.
//! - [`endpoints`]: `endpoints` → URLs `https://`, o primeiro que
//!   responder.
//! - [`link`]: erro → texto humano e espera da próxima tentativa.

pub mod book;
pub mod endpoints;
pub mod link;
pub mod ssh;

pub use book::{Change, HostBook, Remote, plan};
pub use endpoints::{Connected, candidates, connect_first};
pub use link::{Problem, Retry};
