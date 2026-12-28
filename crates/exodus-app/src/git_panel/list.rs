//! O estado da lista de mudanças (dono, 2026-12-28, no jeito da aba
//! Arquivos): o cursor do teclado, o foco, a rolagem e a busca.

use std::path::PathBuf;

use gpui::{AppContext, Context, Entity, FocusHandle, UniformListScrollHandle};

use super::groups::GroupKind;
use super::view::GitView;
use crate::text_edit::TextEditor;
use crate::text_edit::highlight::Plain;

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
    /// O campo da busca.
    pub filter: Entity<TextEditor>,
    /// O texto da busca.
    pub query: String,
    /// Em árvore (pastas) em vez de lista.
    pub tree: bool,
    /// Pastas fechadas na árvore, por grupo.
    pub closed: std::collections::HashSet<(GroupKind, String)>,
}

impl ChangesList {
    pub(super) fn new(cx: &mut Context<GitView>) -> Self {
        Self {
            cursor: None,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            menu: None,
            filter: cx.new(|cx| {
                let style = crate::notes::style::search_field(t!("git.filter"));
                TextEditor::new("", style, Box::new(Plain), cx)
            }),
            query: String::new(),
            tree: false,
            closed: std::collections::HashSet::new(),
        }
    }
}

impl GitView {
    /// O caminho completo de um arquivo do repositório (o status vem
    /// relativo à raiz, não à pasta do terminal).
    pub(super) fn full_path(&self, rel: &str) -> Option<PathBuf> {
        self.repo.as_ref().map(|r| r.root().join(rel))
    }
}
