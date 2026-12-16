//! Painel direito (DESIGN.md § Painel direito): o mesmo cartão inset do
//! terminal, com as abas fixas **Git · Arquivos · Notas** no topo. Ctrl+Shift+E
//! (`panel.toggle`) abre e fecha; a casca (`app/panel.rs`) cuida da
//! largura, do arrasto da borda e de salvar no `config.toml`.
//!
//! Carga sob demanda: a vista só nasce no primeiro Ctrl+Shift+E, e as
//! notas só quando a aba Notas aparece (a lista; a nota abre no cartão
//! ao lado dos terminais, pedida pela casca via [`PanelEvent::Note`]). O
//! Git (`crate::git_panel`) também só nasce quando a aba Git aparece; a casca manda o alvo (pasta/processo/host da aba focada) por
//! [`PanelView::set_git_target`], guardado até lá.

pub mod width;

use crate::press::Press;
use std::path::PathBuf;

use exodus_core::config::PanelTab;
use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, px,
};

use crate::app::theme::{self, BORDER, HOVER, SELECTED, TEXT, TEXT_DIM};
use crate::files::{FilesEvent, FilesView, Place};
use crate::git_panel::{GitTarget, GitView};
use crate::notes::{NotesEvent, NotesView};

/// O que o painel avisa à casca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelEvent {
    /// O usuário trocou de aba (a casca salva no `config.toml`).
    TabChanged(PanelTab),
    /// A lista de notas pediu algo (abrir no cartão, fechar a apagada).
    Note(NotesEvent),
    /// O botão de esconder do cabeçalho (o mesmo do Ctrl+Shift+E).
    Hide,
    /// A aba Arquivos pediu para abrir um arquivo no cartão.
    OpenFile(PathBuf),
}

/// Conteúdo do painel (o cartão e a borda de arrastar são da casca).
pub struct PanelView {
    tab: PanelTab,
    notes: Option<Entity<NotesView>>,
    notes_dir: Option<PathBuf>,
    git: Option<Entity<GitView>>,
    git_target: GitTarget,
    files: Option<Entity<FilesView>>,
    /// A pasta dos arquivos (guardada até a aba nascer).
    files_place: Place,
    mono: SharedString,
    focus: FocusHandle,
    /// A nota da aba ativa (passada à lista quando ela nasce).
    active_note: Option<PathBuf>,
    _notes_sub: Option<Subscription>,
    _files_sub: Option<Subscription>,
}

impl EventEmitter<PanelEvent> for PanelView {}

impl PanelView {
    /// Painel na aba `tab`; `notes_dir` = `~/.config/exodus/notes/`.
    pub fn new(
        tab: PanelTab,
        notes_dir: Option<PathBuf>,
        mono: SharedString,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            tab,
            notes: None,
            notes_dir,
            git: None,
            git_target: GitTarget::default(),
            files: None,
            files_place: Place::None,
            mono,
            focus: cx.focus_handle(),
            active_note: None,
            _notes_sub: None,
            _files_sub: None,
        }
    }

    /// A aba na tela.
    #[must_use]
    pub const fn tab(&self) -> PanelTab {
        self.tab
    }

    /// As notas, se já foram criadas.
    #[must_use]
    pub const fn notes(&self) -> Option<&Entity<NotesView>> {
        self.notes.as_ref()
    }

    /// Troca de aba (cria as notas no primeiro uso).
    pub fn set_tab(&mut self, tab: PanelTab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            cx.emit(PanelEvent::TabChanged(tab));
        }
        self.focus_content(window, cx);
        cx.notify();
    }

    /// Põe o foco no conteúdo da aba.
    pub fn focus_content(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.tab {
            PanelTab::Notes => self.ensure_notes(window, cx).map(|n| n.focus_handle(cx)),
            PanelTab::Git => Some(self.ensure_git(window, cx).focus_handle(cx)),
            PanelTab::Files => Some(self.ensure_files(window, cx).focus_handle(cx)),
        };
        window.focus(&target.unwrap_or_else(|| self.focus.clone()), cx);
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

    /// A pasta do último terminal focado (a aba Arquivos segue).
    pub fn set_files_place(&mut self, place: Place, cx: &mut Context<Self>) {
        if let Some(files) = &self.files {
            let p = place.clone();
            files.update(cx, |f, cx| f.set_place(p, cx));
        }
        self.files_place = place;
    }

    /// A aba Arquivos, se já foi criada (a casca marca o arquivo aberto).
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

    fn tab_button(&self, tab: PanelTab, label: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let active = self.tab == tab;
        div()
            .id(label)
            .h(px(24.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .text_size(px(12.0))
            .text_color(theme::color(if active { TEXT } else { TEXT_DIM }))
            .when(active, |d| d.bg(theme::color(SELECTED)))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_press(cx.listener(move |p, _, window, cx| p.set_tab(tab, window, cx)))
            .child(label)
            .into_any_element()
    }

    fn git_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let git = self.ensure_git(window, cx);
        div().size_full().child(git).into_any_element()
    }

    fn files_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let files = self.ensure_files(window, cx);
        div().size_full().child(files).into_any_element()
    }

    fn notes_body(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        match self.ensure_notes(window, cx) {
            Some(notes) => div().size_full().child(notes).into_any_element(),
            None => div()
                .p(px(14.0))
                .text_size(px(12.5))
                .text_color(theme::color(TEXT_DIM))
                .child(t!("notes.unavailable"))
                .into_any_element(),
        }
    }
}

impl Focusable for PanelView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.tab {
            PanelTab::Git => self.git_body(window, cx),
            PanelTab::Notes => self.notes_body(window, cx),
            PanelTab::Files => self.files_body(window, cx),
        };
        div()
            .id("panel")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(30.0))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .px(px(6.0))
                    .border_b_1()
                    .border_color(theme::color(BORDER))
                    .child(self.tab_button(PanelTab::Git, t!("panel.tab_git"), cx))
                    .child(self.tab_button(PanelTab::Files, t!("panel.tab_files"), cx))
                    .child(self.tab_button(PanelTab::Notes, t!("panel.tab_notes"), cx))
                    .child(div().flex_1())
                    .child(
                        crate::app::chrome::small_svg_button(
                            "panel-hide",
                            crate::app::chrome::icon::PANEL,
                        )
                        .tooltip(crate::app::history_tip::text(t!("panel.hide")))
                        .on_press(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Hide))),
                    ),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}
