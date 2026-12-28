//! Lógica do Exodus sem interface: configuração, atalhos, detecção de
//! ícones, agentes e histórico, retomada dos agentes, hosts, notas, git,
//! portas encaminhadas, versão nova e janela.
//!
//! Não depende de GPUI nem do motor de terminal: compila rápido e é testada
//! sozinha. O app (`exodus-app`) só desenha o que esta crate decide.

pub mod agent_title;
pub mod agents;
pub mod config;
pub mod detect;
pub mod format;
pub mod git;
pub mod hosts;
pub mod keymap;
pub mod moses;
pub mod names;
pub mod notes;
pub mod ports;
pub mod releases;
pub mod resume;
pub mod search;
pub mod sort;
pub mod update;
pub mod window_buttons;
pub mod window_state;
