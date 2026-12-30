//! Testes de integração do `exodus-proto` num binário só: um binário por
//! arquivo repetia o link de todas as dependências e enchia o disco.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

mod support;

mod fixtures;
mod fs;
mod integration;
mod lifecycle;
mod remote;
mod tunnel;
mod upload;
