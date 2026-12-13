//! A vista das notas no painel direito: lista (com busca) ou a nota
//! aberta (editor/prévia). Criada só no primeiro uso do painel; o estado
//! mora em `NotesState`, aqui só a cola com o GPUI: editor, autosave por
//! timer, vigia da pasta e flush ao sair do app.

use std::path::PathBuf;
use std::time::Duration;

use exodus_core::notes::{AUTOSAVE_DELAY, Resolution, SaveOutcome, SystemClock};
use gpui::{
    AppContext, Context, Entity, FocusHandle, Focusable, SharedString, Subscription, Task, Window,
};
use notify::RecommendedWatcher;

use super::markdown::Markdown;
use super::preview::{self, Block};
use super::state::{DiskChange, NotesState};
use super::style;
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};

/// Folga depois do debounce do core antes do `tick` (o timer pode
/// acordar um pouco antes).
const TICK_SLACK: Duration = Duration::from_millis(20);
/// Junta rajadas de eventos do disco (um save = vários eventos).
const DISK_DEBOUNCE: Duration = Duration::from_millis(120);

/// Tela das notas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Screen {
    List,
    Note,
}

/// As notas no painel.
pub struct NotesView {
    pub(super) state: Option<NotesState<SystemClock>>,
    pub(super) error: Option<SharedString>,
    pub(super) screen: Screen,
    pub(super) preview: Option<Vec<Block>>,
    pub(super) editor: Entity<TextEditor>,
    pub(super) search: Entity<TextEditor>,
    pub(super) rename: Option<Entity<TextEditor>>,
    pub(super) confirm_delete: bool,
    pub(super) conflict: bool,
    pub(super) mono: SharedString,
    pub(super) focus: FocusHandle,
    pub(super) rename_sub: Option<Subscription>,
    save_task: Option<Task<()>>,
    _watch_task: Option<Task<()>>,
    _watcher: Option<RecommendedWatcher>,
    _subs: Vec<Subscription>,
}

impl NotesView {
    /// Abre a pasta `dir` (cria se faltar) e começa a vigiar.
    pub fn new(dir: PathBuf, mono: SharedString, window: &Window, cx: &mut Context<Self>) -> Self {
        let editor_style = style::editor(&mono);
        let editor =
            cx.new(|cx| TextEditor::new("", editor_style, Box::new(Markdown::default()), cx));
        let search_style = style::field(&mono, "Buscar notas");
        let search = cx.new(|cx| TextEditor::new("", search_style, Box::new(Plain), cx));
        let (state, error) = match NotesState::open(&dir, SystemClock::new()) {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(format!("notas indisponíveis: {e}").into())),
        };
        let subs = vec![
            cx.subscribe(&editor, Self::on_editor),
            cx.subscribe_in(&search, window, Self::on_search),
            cx.on_app_quit(|this: &mut Self, _| {
                this.shutdown();
                async {}
            }),
        ];
        let mut view = Self {
            state,
            error,
            screen: Screen::List,
            preview: None,
            editor,
            search,
            rename: None,
            confirm_delete: false,
            conflict: false,
            mono,
            focus: cx.focus_handle(),
            rename_sub: None,
            save_task: None,
            _watch_task: None,
            _watcher: None,
            _subs: subs,
        };
        view.start_watch(&dir, window, cx);
        view
    }

    fn start_watch(&mut self, dir: &std::path::Path, window: &Window, cx: &mut Context<Self>) {
        let (watcher, rx) = match super::watch::watch(dir) {
            Ok(pair) => pair,
            Err(e) => {
                tracing::warn!(error = %e, "notas: sem vigia da pasta");
                return;
            }
        };
        self._watcher = Some(watcher);
        self._watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            while rx.recv().await.is_ok() {
                cx.background_executor().timer(DISK_DEBOUNCE).await;
                let _ = rx.try_recv();
                if this.update_in(cx, |v, w, cx| v.on_disk(w, cx)).is_err() {
                    break;
                }
            }
        }));
    }

    /// Mostra o erro de uma operação (some na próxima que der certo).
    pub(super) fn report<T>(&mut self, r: Result<T, exodus_core::notes::NoteError>) -> Option<T> {
        match r {
            Ok(v) => {
                self.error = None;
                Some(v)
            }
            Err(e) => {
                tracing::warn!(error = %e, "notas");
                self.error = Some(e.to_string().into());
                None
            }
        }
    }

    /// Abre a nota `id` no editor.
    pub fn open_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let text = state.select(id);
        let Some(text) = self.report(text) else {
            return;
        };
        self.editor.update(cx, |e, cx| e.reset(&text, cx));
        self.screen = Screen::Note;
        self.conflict = false;
        self.confirm_delete = false;
        self.rename = None;
        self.preview = None;
        window.focus(&self.editor.focus_handle(cx), cx);
        cx.notify();
    }

    /// Nota nova, aberta e com o foco no editor.
    pub(super) fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let created = state.create("Nota");
        if let Some(id) = self.report(created) {
            self.open_note(&id, window, cx);
        }
    }

    /// Volta à lista (salva antes).
    pub(super) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state) = self.state.as_mut() {
            let closed = state.close();
            if self.report(closed).is_none() {
                // Conflito sem resolver: fica na nota (o aviso está nela).
                return cx.notify();
            }
            let refreshed = self.state.as_mut().map(NotesState::refresh);
            if let Some(r) = refreshed {
                self.report(r);
            }
        }
        self.screen = Screen::List;
        self.rename = None;
        self.preview = None;
        window.focus(&self.search.focus_handle(cx), cx);
        cx.notify();
    }

    /// Edição ↔ prévia.
    pub(super) fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview.take().is_none() {
            self.preview = Some(preview::parse(&self.editor.read(cx).text()));
        } else {
            window.focus(&self.editor.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Resolve o conflito.
    pub(super) fn resolve(&mut self, how: Resolution, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let resolved = state.resolve(how);
        if let Some(text) = self.report(resolved) {
            if let Some(text) = text {
                self.editor.update(cx, |e, cx| e.set_text(&text, cx));
            }
            self.conflict = false;
        }
        cx.notify();
    }

    fn on_editor(&mut self, editor: Entity<TextEditor>, e: &EditorEvent, cx: &mut Context<Self>) {
        if *e != EditorEvent::Changed {
            return;
        }
        let text = editor.read(cx).text();
        if let Some(state) = self.state.as_mut() {
            state.edit(&text);
        }
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(AUTOSAVE_DELAY + TICK_SLACK)
                .await;
            let _ = this.update(cx, |v, cx| v.autosave(cx));
        }));
    }

    fn on_search(
        &mut self,
        search: &Entity<TextEditor>,
        e: &EditorEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = search.read(cx).text();
        match e {
            EditorEvent::Changed => {
                let r = self.state.as_mut().map(|s| s.set_query(&query));
                if let Some(r) = r {
                    self.report(r);
                }
            }
            EditorEvent::Escape => {
                search.update(cx, |s, cx| s.reset("", cx));
                let r = self.state.as_mut().map(|s| s.set_query(""));
                if let Some(r) = r {
                    self.report(r);
                }
            }
            EditorEvent::Submit => {
                if let Some(id) = self.first_note() {
                    self.open_note(&id, window, cx);
                }
            }
        }
        cx.notify();
    }

    fn first_note(&self) -> Option<String> {
        self.state.as_ref()?.notes().first().map(|n| n.id.clone())
    }

    fn autosave(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let ticked = state.tick();
        match self.report(ticked) {
            Some(SaveOutcome::Conflict) => self.conflict = true,
            Some(SaveOutcome::Waiting) => {
                // Editou de novo no meio: o timer da edição nova cuida.
            }
            _ => {}
        }
        cx.notify();
    }

    fn on_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let changed = state.on_disk_change();
        match self.report(changed) {
            Some(DiskChange::Reloaded(text)) => {
                self.editor.update(cx, |e, cx| e.set_text(&text, cx));
                if self.preview.is_some() {
                    self.preview = Some(preview::parse(&text));
                }
            }
            Some(DiskChange::Conflict) => self.conflict = true,
            Some(DiskChange::Removed) => {
                self.screen = Screen::List;
                self.rename = None;
                self.rename_sub = None;
                self.confirm_delete = false;
                self.conflict = false;
                self.preview = None;
                window.focus(&self.search.focus_handle(cx), cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// Salva a nota aberta agora (fechar o app).
    pub fn flush(&mut self) {
        if let Some(state) = self.state.as_mut() {
            let flushed = state.flush();
            self.report(flushed);
        }
    }

    /// Fim do app: salva, ou guarda a edição em conflito numa nota nova.
    fn shutdown(&mut self) {
        if let Some(state) = self.state.as_mut() {
            state.shutdown();
        }
    }
}

impl Focusable for NotesView {
    /// O que recebe o teclado: a busca na lista, o editor na nota.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        match self.screen {
            Screen::List => self.search.focus_handle(cx),
            Screen::Note => self.editor.focus_handle(cx),
        }
    }
}
