//! Lógica do Exodus sem interface: configuração, atalhos, detecção de
//! ícones, agentes e histórico, hosts, notas, git, versão nova e janela.
//!
//! Não depende de GPUI nem do motor de terminal: compila rápido e é testada
//! sozinha. O app (`exodus-app`) só desenha o que esta crate decide.

pub mod agent_title;
pub mod agents;
pub mod config;
pub mod detect;
pub mod git;
pub mod hosts;
pub mod keymap;
pub mod names;
pub mod notes;
pub mod search;
pub mod sort;
pub mod update;
pub mod window_state;
