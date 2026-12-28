//! O Moses na tela (PLAN § 7.9, DESIGN.md § Moses): o rosto ([`face`]) e
//! o app do perfil ([`MosesView`]), com as rotinas lidas do disco
//! ([`snapshot`]). A conversa é um terminal do Rex (`crate::app::moses`);
//! a lógica fica em `exodus_core::moses`.

pub mod face;
pub mod snapshot;
mod view;

pub use view::{MosesEvent, MosesView};
