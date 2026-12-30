//! O Moses na tela (PLAN § 7.9, DESIGN.md § Moses): o rosto ([`face`]) e
//! o app do perfil ([`MosesView`]), com as rotinas lidas do disco
//! ([`snapshot`]), local ou de outro host ([`remote`]). A conversa é um
//! terminal do Rex (`crate::app::moses`); a lógica fica em
//! `exodus_core::moses`.

pub mod face;
mod lines;
mod place;
pub mod remote;
pub mod snapshot;
mod thumb;
mod view;

pub use place::HostChoice;
pub use view::{MosesEvent, MosesView};
