//! Testes de integração do `exodus-term` num binário só: um binário por
//! arquivo repetia o link de todas as dependências e enchia o disco.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

mod engine;
mod rex_snapshot;
mod search;
