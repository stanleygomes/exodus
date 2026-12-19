//! A linha de comando do Exodus como API para apps de terceiros e agentes
//! (dono, 2026-12-19). Sem UI: o binário `exodus` (em `exodus-app`) lê os
//! argumentos com [`args`], roda as ferramentas locais de [`tools`] e fala
//! com o Exodus aberto via [`client`], no protocolo de [`protocol`] com os
//! métodos de [`api`]. As notas ([`notes`]) também dispensam o app.
//!
//! O que é de terminal (sessões, `send`, `capture`, layout) já é a API do
//! Rex (`rex api list`); aqui fica só o que o client sabe ou faz.

pub mod api;
pub mod args;
pub mod client;
pub mod notes;
pub mod protocol;
pub mod tools;
