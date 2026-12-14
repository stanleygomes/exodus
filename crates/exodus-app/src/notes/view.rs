//! A lista das notas no painel direito, no jeito do Apple Notes: busca,
//! "Nova" e as notas em seções por data. Clicar abre a nota numa aba no
//! centro (a aba de editor em modo nota): a vista só avisa a casca
//! ([`NotesEvent`]). O estado mora em `NotesState`; aqui só a cola com o
//! GPUI: busca, vigia da pasta e a nota da aba ativa marcada.
//!
//! Ler a lista e buscar rodam em `background_spawn` (nunca na thread da
//! UI). Com o painel fechado ou noutra aba, o vigia só junta os caminhos
//! e a vista os confere quando volta a aparecer.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString, Subscription,
    Task, Window,
};
use notify::RecommendedWatcher;

use super::state::{ListJob, NotesState};
use super::style;
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};

/// Junta rajadas de eventos do disco (um save = vários eventos).
const DISK_DEBOUNCE: Duration = Duration::from_millis(120);
/// Caminhos guardados com a vista escondida antes de virar "releia tudo".
const MAX_PENDING: usize = 512;

/// O que a lista pede à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesEvent {
    /// Abrir a nota (arquivo) numa aba.
    Open(PathBuf),
    /// A nota foi para a lixeira: a aba dela fecha sem salvar.
    Trashed(PathBuf),
}

/// A lista das notas no painel.
pub struct NotesView {
    pub(super) state: Option<NotesState>,
    pub(super) error: Option<SharedString>,
    pub(super) search: Entity<TextEditor>,
    /// A nota da aba ativa (marcada na lista).
    pub(super) active: Option<PathBuf>,
    /// A nota que pede confirmação para apagar (clique direito).
    pub(super) confirm: Option<String>,
    list_task: Option<Task<()>>,
    /// Painel aberto na aba Notas.
    visible: bool,
    /// Caminhos que mudaram com a vista escondida (conferidos ao voltar).
    disk_pending: Option<Vec<PathBuf>>,
    _watch_task: Option<Task<()>>,
    _watcher: Option<RecommendedWatcher>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<NotesEvent> for NotesView {}

impl NotesView {
    /// Abre a pasta `dir` (cria se faltar) e começa a vigiar.
    pub fn new(dir: &Path, window: &Window, cx: &mut Context<Self>) -> Self {
        let search_style = style::field(t!("notes.search"));
        let search = cx.new(|cx| TextEditor::new("", search_style, Box::new(Plain), cx));
        let (state, error) = match NotesState::open(dir) {
            Ok(s) => (Some(s), None),
            Err(e) => (None, Some(t!("notes.unavailable_error", error = e).into())),
        };
        let subs = vec![cx.subscribe_in(&search, window, Self::on_search)];
        let mut view = Self {
            state,
            error,
            search,
            active: None,
            confirm: None,
            list_task: None,
            visible: true,
            disk_pending: None,
            _watch_task: None,
            _watcher: None,
            _subs: subs,
        };
        view.start_watch(dir, window, cx);
        if let Some(job) = view.state.as_mut().map(NotesState::list_job) {
            view.relist(job, cx);
        }
        view
    }

    /// Lê a lista numa thread de fundo e a põe quando chega (uma leitura
    /// nova cancela a anterior).
    fn relist(&mut self, job: ListJob, cx: &mut Context<Self>) {
        self.list_task = Some(cx.spawn(async move |this, cx| {
            let listed = cx.background_spawn(async move { job.run() }).await;
            let _ = this.update(cx, |v, cx| {
                let applied = v.state.as_mut().map(|s| s.apply_list(listed));
                if let Some(r) = applied {
                    v.report(r);
                }
                cx.notify();
            });
        }));
    }

    /// O painel mostrou ou escondeu as notas; ao mostrar, confere o que
    /// mudou na pasta enquanto estava escondida.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if let Some(paths) = self.disk_pending.take().filter(|_| visible) {
            self.on_disk(&paths, cx);
        }
    }

    /// A nota da aba ativa mudou (`None` = a aba ativa não é nota).
    pub fn set_active(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.active != path {
            self.active = path;
            cx.notify();
        }
    }

    fn start_watch(&mut self, dir: &Path, window: &Window, cx: &mut Context<Self>) {
        let (watcher, rx) = match super::watch::watch(dir) {
            Ok(pair) => pair,
            Err(e) => {
                tracing::warn!(error = %e, "notas: sem vigia da pasta");
                return;
            }
        };
        self._watcher = Some(watcher);
        self._watch_task = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(mut paths) = rx.recv().await {
                cx.background_executor().timer(DISK_DEBOUNCE).await;
                while let Ok(more) = rx.try_recv() {
                    // Lista vazia = "releia tudo"; continua valendo junta.
                    if more.is_empty() {
                        paths.clear();
                        break;
                    }
                    paths.extend(more);
                }
                if this.update(cx, |v, cx| v.on_disk(&paths, cx)).is_err() {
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
                self.error = Some(crate::i18n::core_text::note_error(&e).into());
                None
            }
        }
    }

    /// Pede à casca para abrir a nota `id`.
    pub(super) fn open(&mut self, id: &str, cx: &mut Context<Self>) {
        self.confirm = None;
        let path = self.state.as_ref().map(|s| s.path(id));
        if let Some(path) = path.and_then(|p| self.report(p)) {
            cx.emit(NotesEvent::Open(path));
        }
        cx.notify();
    }

    /// Nota nova (vazia), aberta numa aba.
    pub(super) fn create(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let created = state.create(t!("notes.default_title"));
        if let Some(path) = self.report(created) {
            cx.emit(NotesEvent::Open(path));
        }
        cx.notify();
    }

    /// Clique direito: pergunta se apaga (de novo: desiste).
    pub(super) fn ask_delete(&mut self, id: &str, cx: &mut Context<Self>) {
        self.confirm = (self.confirm.as_deref() != Some(id)).then(|| id.to_owned());
        cx.notify();
    }

    /// Manda a nota para a lixeira e fecha a aba dela.
    pub(super) fn delete(&mut self, id: &str, cx: &mut Context<Self>) {
        self.confirm = None;
        let Some(state) = self.state.as_mut() else {
            return;
        };
        let deleted = state.delete(id);
        if let Some(path) = self.report(deleted) {
            cx.emit(NotesEvent::Trashed(path));
        }
        cx.notify();
    }

    fn on_search(
        &mut self,
        search: &Entity<TextEditor>,
        e: &EditorEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = search.read(cx).text();
        match e {
            EditorEvent::Changed => {
                if let Some(job) = self.state.as_mut().map(|s| s.set_query(&query)) {
                    self.relist(job, cx);
                }
            }
            EditorEvent::Escape => {
                search.update(cx, |s, cx| s.reset("", cx));
                if let Some(job) = self.state.as_mut().map(|s| s.set_query("")) {
                    self.relist(job, cx);
                }
            }
            EditorEvent::Submit => {
                if let Some(id) = self.first_note() {
                    self.open(&id, cx);
                }
            }
        }
        cx.notify();
    }

    fn first_note(&self) -> Option<String> {
        self.state.as_ref()?.notes().first().map(|n| n.id.clone())
    }

    fn on_disk(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        if !self.visible {
            return self.defer_disk(paths);
        }
        if let Some(job) = self.state.as_mut().and_then(|s| s.on_disk_change(paths)) {
            self.relist(job, cx);
        }
        cx.notify();
    }

    /// Escondida: junta os caminhos para conferir ao aparecer. Lista
    /// vazia = releia tudo (também quando junta demais).
    fn defer_disk(&mut self, paths: &[PathBuf]) {
        match &mut self.disk_pending {
            None => self.disk_pending = Some(paths.to_vec()),
            Some(all) if all.is_empty() => {}
            Some(pending) if paths.is_empty() || pending.len() > MAX_PENDING => pending.clear(),
            Some(pending) => pending.extend_from_slice(paths),
        }
    }
}

impl Focusable for NotesView {
    /// O teclado vai para a busca.
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}
