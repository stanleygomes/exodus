//! Exodus: client desktop do Rex para Linux (GPUI).
//!
//! - [`connection`]: cola proto ↔ term, sem UI (testável sem janela).
//! - [`fleet`]: várias máquinas (lista de hosts, endereço, estado), sem UI.
//! - [`terminal_view`]: um terminal na tela (desenho + entrada).
//! - [`app`]: a janela (o M5 põe a lateral e as abas aqui).
//! - [`notify`]: notificações nativas e contador da dock (D-Bus).
//! - [`panel`]: painel direito; [`notes`] e [`git_panel`] são as abas.
//! - [`settings`]: config ao vivo e a janela de Configurações (M7).
//! - [`power`]: impedir suspensão; [`glass`]: vidro Automático.
//! - [`icons`]: glifos SVG do Simple Icons para os ícones das abas.
//! - [`blink`]: fase do cursor piscante (terminal e editor).
//! - [`motion`]: curvas e molas das animações.
//! - [`press`]: clique de ação sempre com a mãozinha.
//! - [`i18n`]: textos da interface (catálogos `locales/*.toml`).
//! - [`bench`] e [`probe`]: medições do M4 (`make bench`).

// Primeiro: os macros `t!`/`tp!` valem para todos os módulos abaixo.
#[macro_use]
pub mod i18n;

pub mod app;
pub mod bench;
pub mod blink;
pub mod cli;
pub mod connection;
pub mod dir_watch;
pub mod editor;
pub mod files;
pub mod fleet;
pub mod fonts;
pub mod git_panel;
pub mod glass;
pub mod icons;
pub mod ipc;
pub mod motion;
pub mod notes;
pub mod notify;
pub mod panel;
pub mod path_text;
pub mod power;
pub mod press;
pub mod private;
pub mod probe;
pub mod readable;
pub mod settings;
pub mod terminal_view;
pub mod text_edit;
pub mod trace;
pub mod update_check;
pub mod workspace;
