//! Exodus: client desktop do Rex para Linux (GPUI).
//!
//! - [`connection`]: cola proto ↔ term, sem UI (testável sem janela).
//! - [`terminal_view`]: um terminal na tela (desenho + entrada).
//! - [`app`]: a janela (o M5 põe a lateral e as abas aqui).
//! - [`bench`] e [`probe`]: medições do M4 (`make bench`).

pub mod app;
pub mod bench;
pub mod cli;
pub mod connection;
pub mod probe;
pub mod terminal_view;
pub mod trace;
pub mod workspace;
