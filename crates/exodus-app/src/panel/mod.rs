//! As vistas dos apps que viram painéis (DESIGN.md § Apps como painéis):
//! **Git · Arquivos · Notas**. Uma vista de cada para a janela toda; a
//! aba ativa decide onde elas aparecem (`workspace::dock`), e a casca
//! (`app/dock*.rs`) desenha o cartão de cada uma na árvore dos painéis.
//!
//! Carga sob demanda: cada vista só nasce na primeira vez que o app
//! aparece. O Git (`crate::git_panel`) recebe o alvo (pasta/processo/host
//! do terminal focado) por [`PanelView::set_git_target`], guardado até lá.

use std::path::PathBuf;

use gpui::{
    AnyView, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, SharedString,
    Subscription, Window,
};

use crate::files::{FilesEvent, FilesView, Place};
use crate::git_panel::list_menu::GitEvent;
use crate::git_panel::{GitTarget, GitView};
use crate::moses::{MosesEvent, MosesView};
use crate::notes::{NotesEvent, NotesView};
use crate::workspace::dock::App;

/// O que o painel avisa à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelEvent {
    /// A lista de notas pediu algo (abrir no cartão, fechar a apagada).
    Note(NotesEvent),
    /// A aba Arquivos pediu para abrir um arquivo no cartão.
    OpenFile(PathBuf),
    /// A aba Arquivos pediu uma aba de terminal nesta pasta.
    Terminal(PathBuf),
    /// O Git pediu para mostrar o arquivo na aba Arquivos.
    Reveal(PathBuf),
    /// O Moses pediu Configurações › Agente.
    MosesSettings,
    /// O Moses pediu um arquivo da pasta dele (pode ser de outro host).
    MosesFile(PathBuf),
    /// O Moses mostra a pasta de outro host: reler de lá.
    MosesRefresh,
    /// Trocar o host do agente (`local` = este computador).
    MosesHost(String),
}

/// As vistas dos apps (o cartão de cada um é da casca).
pub struct PanelView {
    notes: Option<Entity<NotesView>>,
    notes_dir: Option<PathBuf>,
    git: Option<Entity<GitView>>,
    git_target: GitTarget,
    files: Option<Entity<FilesView>>,
    moses: Option<Entity<MosesView>>,
    /// O `[moses]` (guardado até o app nascer).
    moses_config: exodus_core::config::Moses,
    /// A pasta dos arquivos (guardada até a aba nascer).
    files_place: Place,
    mono: SharedString,
    /// A nota da aba ativa (passada à lista quando ela nasce).
    active_note: Option<PathBuf>,
    _notes_sub: Option<Subscription>,
    _files_sub: Option<Subscription>,
    _git_sub: Option<Subscription>,
    _moses_sub: Option<Subscription>,
}

impl EventEmitter<PanelEvent> for PanelView {}

impl PanelView {
    /// Sem vista nenhuma ainda; `notes_dir` = `~/.config/exodus/notes/`.
    #[must_use]
    pub fn new(notes_dir: Option<PathBuf>, mono: SharedString) -> Self {
        Self {
            notes: None,
            notes_dir,
            git: None,
            git_target: GitTarget::default(),
            files: None,
            moses: None,
            moses_config: exodus_core::config::Moses::default(),
            files_place: Place::None,
            mono,
            active_note: None,
            _notes_sub: None,
            _files_sub: None,
            _git_sub: None,
            _moses_sub: None,
        }
    }

    /// As notas, se já foram criadas.
    #[must_use]
    pub const fn notes(&self) -> Option<&Entity<NotesView>> {
        self.notes.as_ref()
    }

    /// A vista do app (criada no primeiro uso); `None` = Notas sem pasta.
    pub fn view(
        &mut self,
        app: App,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyView> {
        match app {
            App::Git => Some(self.ensure_git(window, cx).into()),
            App::Files => Some(self.ensure_files(window, cx).into()),
            App::Notes => self.ensure_notes(window, cx).map(Into::into),
            App::Moses => Some(self.ensure_moses(cx).into()),
        }
    }

    /// A vista do app, se já nasceu (o desenho não cria nada).
    #[must_use]
    pub fn existing(&self, app: App) -> Option<AnyView> {
        match app {
            App::Git => self.git.clone().map(Into::into),
            App::Files => self.files.clone().map(Into::into),
            App::Notes => self.notes.clone().map(Into::into),
            App::Moses => self.moses.clone().map(Into::into),
        }
    }

    /// Onde o foco cai no app (o da vista; Notas sem pasta, nenhum).
    pub fn focus_of(
        &mut self,
        app: App,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<FocusHandle> {
        match app {
            App::Git => Some(self.ensure_git(window, cx).focus_handle(cx)),
            App::Files => Some(self.ensure_files(window, cx).focus_handle(cx)),
            App::Notes => self.ensure_notes(window, cx).map(|n| n.focus_handle(cx)),
            App::Moses => Some(self.ensure_moses(cx).focus_handle(cx)),
        }
    }

    /// A vista do Git, se já foi criada (o painel do diff desenha dela).
    #[must_use]
    pub const fn git(&self) -> Option<&Entity<GitView>> {
        self.git.as_ref()
    }

    /// O alvo do Git (aba focada) que a casca viu por último.
    #[must_use]
    pub const fn git_target(&self) -> &GitTarget {
        &self.git_target
    }

    /// A aba focada mudou: o Git segue (se já existe; senão guarda).
    pub fn set_git_target(
        &mut self,
        target: GitTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(git) = &self.git {
            let t = target.clone();
            git.update(cx, |g, cx| g.set_target(t, window, cx));
        }
        self.git_target = target;
    }

    /// O Git está na tela (painel aberto na aba Git)?
    pub fn set_git_visible(&self, visible: bool, cx: &mut Context<Self>) {
        if let Some(git) = &self.git {
            git.update(cx, |g, cx| g.set_visible(visible, cx));
        }
    }

    /// As notas estão na tela (painel aberto na aba Notas)? Escondidas,
    /// o vigia da pasta só junta o que mudou.
    pub fn set_notes_visible(&self, visible: bool, cx: &mut Context<Self>) {
        if let Some(notes) = &self.notes {
            notes.update(cx, |n, cx| n.set_visible(visible, cx));
        }
    }

    /// A nota da aba ativa (marcada na lista; `None` = não é nota).
    pub fn set_active_note(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        self.active_note.clone_from(&path);
        if let Some(notes) = &self.notes {
            notes.update(cx, |n, cx| n.set_active(path, cx));
        }
    }

    fn ensure_git(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<GitView> {
        if let Some(git) = &self.git {
            return git.clone();
        }
        let (target, mono) = (self.git_target.clone(), self.mono.clone());
        let git = cx.new(|cx| GitView::new(target, mono, window, cx));
        self._git_sub = Some(cx.subscribe(&git, |_, _, e: &GitEvent, cx| match e {
            GitEvent::OpenFile(path) => cx.emit(PanelEvent::OpenFile(path.clone())),
            GitEvent::Reveal(path) => cx.emit(PanelEvent::Reveal(path.clone())),
            GitEvent::Terminal(dir) => cx.emit(PanelEvent::Terminal(dir.clone())),
        }));
        self.git = Some(git.clone());
        git
    }

    fn ensure_files(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<FilesView> {
        if let Some(files) = &self.files {
            return files.clone();
        }
        let place = self.files_place.clone();
        let files = cx.new(|cx| FilesView::new(place, window, cx));
        self._files_sub = Some(cx.subscribe(&files, |_, _, e: &FilesEvent, cx| match e {
            FilesEvent::Open(path) => cx.emit(PanelEvent::OpenFile(path.clone())),
            FilesEvent::Terminal(dir) => cx.emit(PanelEvent::Terminal(dir.clone())),
        }));
        self.files = Some(files.clone());
        files
    }

    /// A pasta do último terminal focado (a aba Arquivos segue).
    pub fn set_files_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if let Some(files) = &self.files {
            let p = place.clone();
            files.update(cx, |f, cx| f.set_place(p, cx));
        }
        self.files_place = place;
    }

    /// A aba Arquivos, criada agora se ainda não existe.
    pub fn files_now(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<FilesView> {
        self.ensure_files(window, cx)
    }

    /// Arquivos, se já foi criada (a casca marca o arquivo aberto).
    #[must_use]
    pub const fn files(&self) -> Option<&Entity<FilesView>> {
        self.files.as_ref()
    }

    fn ensure_notes(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<NotesView>> {
        if self.notes.is_none() {
            let dir = self.notes_dir.clone()?;
            let active = self.active_note.clone();
            let notes = cx.new(|cx| {
                let mut view = NotesView::new(&dir, window, cx);
                view.set_active(active, cx);
                view
            });
            self._notes_sub = Some(cx.subscribe(&notes, |_, _, e: &NotesEvent, cx| {
                cx.emit(PanelEvent::Note(e.clone()));
            }));
            self.notes = Some(notes);
        }
        self.notes.clone()
    }

    fn ensure_moses(&mut self, cx: &mut Context<Self>) -> Entity<MosesView> {
        if let Some(moses) = &self.moses {
            return moses.clone();
        }
        let home = exodus_core::config::Paths::from_env()
            .ok()
            .map(|p| exodus_core::moses::Home::new(&p));
        let config = self.moses_config.clone();
        let moses = cx.new(|cx| MosesView::new(home, config, cx));
        self._moses_sub = Some(cx.subscribe(&moses, |_, _, e: &MosesEvent, cx| match e {
            MosesEvent::Open(path) => cx.emit(PanelEvent::MosesFile(path.clone())),
            MosesEvent::Configure => cx.emit(PanelEvent::MosesSettings),
            MosesEvent::Refresh => cx.emit(PanelEvent::MosesRefresh),
            MosesEvent::SetHost(id) => cx.emit(PanelEvent::MosesHost(id.clone())),
        }));
        self.moses = Some(moses.clone());
        moses
    }

    /// O `[moses]` mudou (o perfil mostra comando, nome e foto).
    pub fn set_moses(&mut self, config: exodus_core::config::Moses, cx: &mut Context<Self>) {
        if let Some(moses) = &self.moses {
            let c = config.clone();
            moses.update(cx, |m, cx| m.set_config(c, cx));
        }
        self.moses_config = config;
    }

    /// O app do Moses, se já nasceu (a casca passa hosts e a pasta remota).
    pub fn moses_view(&self) -> Option<Entity<MosesView>> {
        self.moses.clone()
    }
}
