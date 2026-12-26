//! As vistas dos apps que viram painéis (DESIGN.md § Apps como painéis):
//! **Git · Arquivos · Notas · Portas**. Uma vista de cada para a janela toda; a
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
use crate::git_panel::{GitTarget, GitView};
use crate::notes::{NotesEvent, NotesView};
use crate::ports_view::{PortsEvent, PortsView};
use crate::workspace::dock::App;

/// O que o painel avisa à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelEvent {
    /// A lista de notas pediu algo (abrir no cartão, fechar a apagada).
    Note(NotesEvent),
    /// A aba Arquivos pediu para abrir um arquivo no cartão.
    OpenFile(PathBuf),
    /// O app Portas pediu para abrir ou fechar uma porta.
    Ports(PortsEvent),
}

/// As vistas dos apps (o cartão de cada um é da casca).
pub struct PanelView {
    notes: Option<Entity<NotesView>>,
    notes_dir: Option<PathBuf>,
    git: Option<Entity<GitView>>,
    git_target: GitTarget,
    files: Option<Entity<FilesView>>,
    ports: Option<Entity<PortsView>>,
    /// A pasta dos arquivos (guardada até a aba nascer).
    files_place: Place,
    mono: SharedString,
    /// A nota da aba ativa (passada à lista quando ela nasce).
    active_note: Option<PathBuf>,
    _notes_sub: Option<Subscription>,
    _files_sub: Option<Subscription>,
    _ports_sub: Option<Subscription>,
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
            ports: None,
            files_place: Place::None,
            mono,
            active_note: None,
            _notes_sub: None,
            _files_sub: None,
            _ports_sub: None,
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
            App::Ports => Some(self.ensure_ports(window, cx).into()),
        }
    }

    /// A vista do app, se já nasceu (o desenho não cria nada).
    #[must_use]
    pub fn existing(&self, app: App) -> Option<AnyView> {
        match app {
            App::Git => self.git.clone().map(Into::into),
            App::Files => self.files.clone().map(Into::into),
            App::Notes => self.notes.clone().map(Into::into),
            App::Ports => self.ports.clone().map(Into::into),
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
            App::Ports => Some(self.ensure_ports(window, cx).focus_handle(cx)),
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
        }));
        self.files = Some(files.clone());
        files
    }

    fn ensure_ports(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PortsView> {
        if let Some(ports) = &self.ports {
            return ports.clone();
        }
        let ports = cx.new(|cx| PortsView::new(window, cx));
        self._ports_sub = Some(cx.subscribe(&ports, |_, _, e: &PortsEvent, cx| {
            cx.emit(PanelEvent::Ports(e.clone()));
        }));
        self.ports = Some(ports.clone());
        ports
    }

    /// O app Portas, se já foi criado (a casca manda as linhas).
    #[must_use]
    pub const fn ports(&self) -> Option<&Entity<PortsView>> {
        self.ports.as_ref()
    }

    /// A pasta do último terminal focado (a aba Arquivos segue).
    pub fn set_files_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if let Some(files) = &self.files {
            let p = place.clone();
            files.update(cx, |f, cx| f.set_place(p, cx));
        }
        self.files_place = place;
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
}
