//! Testes de integração do `exodus-app` num binário só: um binário por
//! arquivo repetia o link de todas as dependências e enchia o disco.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

mod support;

mod agents;
mod colors;
mod connection;
mod edges;
mod find;
mod hosts;
mod hover_display;
mod i18n;
mod keys_import;
mod moses_remote;
mod pointer;
mod settings;
mod sidebar;
mod ssh_tunnel;
mod structure;
