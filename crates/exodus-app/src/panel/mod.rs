//! Painel direito (DESIGN.md § Painel direito): o mesmo cartão inset do
//! terminal, com as abas fixas **Git · Notas** no topo. Ctrl+Shift+E
//! (`panel.toggle`) abre e fecha; a casca (`app/panel.rs`) cuida da
//! largura, do arrasto da borda e de salvar no `config.toml`.
//!
//! Carga sob demanda: a vista só nasce no primeiro Ctrl+Shift+E (ou ao
//! abrir uma nota pela busca global), e as notas só quando a aba Notas
//! aparece. O Git é do M11: a aba já existe e mostra um espaço reservado;
//! basta trocar [`PanelView::git_body`] pela vista do Git.

pub mod width;

use std::path::PathBuf;

use exodus_core::config::PanelTab;
use gpui::{
    AnyElement, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::app::theme::{self, BORDER, HOVER, SELECTED, TEXT, TEXT_DIM};
use crate::notes::NotesView;

/// O que o painel avisa à casca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelEvent {
    /// O usuário trocou de aba (a casca salva no `config.toml`).
    TabChanged(PanelTab),
}

/// Conteúdo do painel (o cartão e a borda de arrastar são da casca).
pub struct PanelView {
    tab: PanelTab,
    notes: Option<Entity<NotesView>>,
    notes_dir: Option<PathBuf>,
    mono: SharedString,
    focus: FocusHandle,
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
            mono,
            focus: cx.focus_handle(),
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

    /// Abre a nota `id` na aba Notas.
    pub fn open_note(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.set_tab(PanelTab::Notes, window, cx);
        if let Some(notes) = self.ensure_notes(window, cx) {
            notes.update(cx, |n, cx| n.open_note(id, window, cx));
        }
    }

    /// Põe o foco no conteúdo da aba.
    pub fn focus_content(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = match self.tab {
            PanelTab::Notes => self.ensure_notes(window, cx).map(|n| n.focus_handle(cx)),
            PanelTab::Git => None,
        };
        window.focus(&target.unwrap_or_else(|| self.focus.clone()), cx);
    }

    /// Salva a nota aberta agora.
    pub fn flush(&self, cx: &mut gpui::App) {
        if let Some(notes) = &self.notes {
            notes.update(cx, |n, _| n.flush());
        }
    }

    fn ensure_notes(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<NotesView>> {
        if self.notes.is_none() {
            let dir = self.notes_dir.clone()?;
            let mono = self.mono.clone();
            self.notes = Some(cx.new(|cx| NotesView::new(dir, mono, window, cx)));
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
            .on_click(cx.listener(move |p, _, window, cx| p.set_tab(tab, window, cx)))
            .child(label)
            .into_any_element()
    }

    /// Espaço reservado da aba Git até o M11.
    fn git_body() -> AnyElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .text_size(px(12.5))
            .text_color(theme::color(TEXT_DIM))
            .child("Git")
            .child("mudanças, diff e commits chegam no M11")
            .into_any_element()
    }

    fn notes_body(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        match self.ensure_notes(window, cx) {
            Some(notes) => div().size_full().child(notes).into_any_element(),
            None => div()
                .p(px(14.0))
                .text_size(px(12.5))
                .text_color(theme::color(TEXT_DIM))
                .child("notas indisponíveis: pasta de configuração não encontrada")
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
            PanelTab::Git => Self::git_body(),
            PanelTab::Notes => self.notes_body(window, cx),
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
                    .child(self.tab_button(PanelTab::Git, "Git", cx))
                    .child(self.tab_button(PanelTab::Notes, "Notas", cx)),
            )
            .child(div().flex_1().min_h_0().child(body))
    }
}
