//! Notas na casca: a lista do painel pede e a nota abre como aba de
//! editor em modo nota (`crate::editor::note`), na sessão da aba ativa.
//! O nome da aba é o título da nota (primeira linha); apagar a nota fecha
//! a aba dela sem salvar.

use std::path::{Path, PathBuf};

use exodus_core::notes::NoteStore;
use gpui::{Context, Window};

use super::Root;
use crate::notes::NotesEvent;
use crate::workspace::{TabKey, TabKind};

impl Root {
    /// O arquivo é uma nota (um `.md` visível direto na pasta das notas)?
    pub(super) fn is_note(&self, path: &Path) -> bool {
        let Some(dir) = self.editors.notes_dir.as_deref() else {
            return false;
        };
        let visible = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".md") && !n.starts_with('.'));
        visible && path.parent() == Some(dir)
    }

    /// Abre a nota `id` numa aba (Enter na busca global).
    pub(super) fn open_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let path = self
            .editors
            .notes_dir
            .as_ref()
            .and_then(|d| NoteStore::new(d).and_then(|s| s.path(id)).ok());
        if let Some(path) = path {
            self.open_editor(path, None, None, window, cx);
        }
    }

    /// O que a lista de notas pediu.
    pub(super) fn on_note_event(
        &mut self,
        e: &NotesEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match e {
            NotesEvent::Open(path) => self.open_editor(path.clone(), None, None, window, cx),
            NotesEvent::Trashed(path) => {
                for key in self.ws.editors_of(&path.to_string_lossy()) {
                    if self.active.as_ref() == Some(&key) {
                        self.fallback = self.neighbor(&key);
                    }
                    self.drop_editor(&key, cx);
                }
            }
        }
    }

    /// A nota da aba ativa, se ela é uma.
    pub(super) fn active_note(&self) -> Option<PathBuf> {
        let tab = self.ws.tab(self.active.as_ref()?)?;
        match &tab.kind {
            TabKind::Editor { path, .. } => {
                let path = PathBuf::from(path);
                self.is_note(&path).then_some(path)
            }
            TabKind::Terminal => None,
        }
    }

    /// A aba de uma nota leva o título dela (lê só o começo do arquivo).
    pub(super) fn label_note(&mut self, key: &TabKey) {
        let Some(TabKind::Editor { path, .. }) = self.ws.tab(key).map(|t| &t.kind) else {
            return;
        };
        let path = PathBuf::from(path);
        if key.host != super::LOCAL_HOST || !self.is_note(&path) {
            return;
        }
        self.ws.set_place(key, t!("panel.tab_notes"));
        let (Some(dir), Some(id)) = (path.parent(), path.file_stem().and_then(|s| s.to_str()))
        else {
            return;
        };
        let title = NoteStore::new(dir)
            .and_then(|s| s.summary(id))
            .map(|n| n.title);
        if let Ok(title) = title {
            let title = if title.is_empty() {
                t!("notes.untitled").to_owned()
            } else {
                title
            };
            self.ws.set_label(key, &title);
        }
    }
}
