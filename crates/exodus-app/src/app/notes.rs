//! Notas na casca: a lista do painel pede e a nota abre no cartão ao lado
//! dos terminais, o mesmo da aba Arquivos (`super::file_card`): o editor
//! de sempre, com Ctrl+S. Apagar a nota fecha o cartão dela sem salvar.

use std::path::PathBuf;

use exodus_core::notes::NoteStore;
use gpui::{App, Context, Window};

use super::Root;
use crate::notes::NotesEvent;

impl Root {
    /// A pasta das notas (`~/.config/exodus/notes/`).
    fn notes_dir(&self, cx: &App) -> Option<PathBuf> {
        let paths = self.live.read(cx).store().paths();
        paths.map(exodus_core::config::Paths::notes_dir)
    }

    /// Abre a nota `id` no cartão (Enter na busca global).
    pub(super) fn open_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let path = self
            .notes_dir(cx)
            .and_then(|d| NoteStore::new(d).and_then(|s| s.path(id)).ok());
        if let Some(path) = path {
            self.open_file_card(path, None, window, cx);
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
            NotesEvent::Open(path) => self.open_file_card(path.clone(), None, window, cx),
            NotesEvent::Trashed(path) => self.drop_file_card(path, cx),
        }
    }

    /// A nota aberta no cartão, se é uma (um `.md` visível direto na
    /// pasta das notas).
    pub(super) fn active_note(&self, cx: &App) -> Option<PathBuf> {
        let path = self.file_card_path()?;
        let dir = self.notes_dir(cx)?;
        let visible = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".md") && !n.starts_with('.'));
        (visible && path.parent() == Some(dir.as_path())).then(|| path.to_path_buf())
    }
}
