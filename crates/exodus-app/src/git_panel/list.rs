//! O estado da lista de mudanças (dono, 2026-12-28, no jeito da aba
//! Arquivos): o cursor do teclado, o foco e a rolagem da lista.

use std::path::PathBuf;

use gpui::{Context, FocusHandle, UniformListScrollHandle};

use super::groups::GroupKind;
use super::target::Place;
use super::view::GitView;

/// A lista de mudanças.
pub(super) struct ChangesList {
    /// A linha do cursor do teclado (grupo e caminho).
    pub cursor: Option<(GroupKind, String)>,
    /// O foco da lista (↑/↓, Espaço, Enter).
    pub focus: FocusHandle,
    /// A rolagem.
    pub scroll: UniformListScrollHandle,
    /// O menu de clique direito aberto.
    pub menu: Option<super::list_menu::RowMenu>,
}

impl ChangesList {
    pub(super) fn new(cx: &mut Context<GitView>) -> Self {
        Self {
            cursor: None,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            menu: None,
        }
    }
}

impl GitView {
    /// O caminho completo de um arquivo do repositório.
    pub(super) fn full_path(&self, rel: &str) -> Option<PathBuf> {
        match &self.place {
            Place::Repo(root) => Some(root.join(rel)),
            _ => None,
        }
    }
}
