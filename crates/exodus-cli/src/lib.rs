//! A linha de comando do Exodus como API para apps de terceiros e agentes
//! (dono, 2026-12-19). Sem UI: o binário `exodus` (em `exodus-app`) lê os
//! argumentos com [`args`], roda as ferramentas locais de [`tools`] e fala
//! com o Exodus aberto via [`client`], no protocolo de [`protocol`] com os
//! métodos de [`api`]. As notas ([`notes`]) também dispensam o app, e
//! [`skill`] diz onde cada agente lê a skill do Exodus. As rotinas do
//! Moses ([`moses`]) rodam sem o app, pelo `systemd --user`.
//!
//! O que é de terminal (sessões, `send`, `capture`, layout) já é a API do
//! Rex (`rex api list`); aqui fica só o que o client sabe ou faz.

pub mod api;
pub mod args;
pub mod client;
pub mod moses;
pub mod notes;
pub mod protocol;
pub mod skill;
pub mod tools;
