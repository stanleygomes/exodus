//! Exodus: client desktop do Rex para Linux (GPUI).
//!
//! - [`connection`]: cola proto ↔ term, sem UI (testável sem janela).
//! - [`terminal_view`]: um terminal na tela (desenho + entrada).
//! - [`app`]: a janela (o M5 põe a lateral e as abas aqui).

pub mod app;
pub mod cli;
pub mod connection;
pub mod terminal_view;
pub mod trace;
