//! O arquivo aberto pela aba Arquivos no cartão ao lado dos terminais
//! (dono, 2026-12-16: "no mesmo padrão do diff"). É o editor de sempre
//! (`EditorTab`: realce, Ctrl+S, aviso de mudança no disco), só que num
//! cartão em vez de numa aba. Trocar de arquivo ou fechar com mudança não
//! salva pergunta antes, pelo aviso do próprio editor.

use std::path::{Path, PathBuf};

use exodus_core::config::PanelTab;
use exodus_proto::BlockId;
use gpui::{AppContext, Context, Entity, Focusable, IntoElement, Subscription, Window};

use super::Root;
use super::diff_card::{Shown, Side};
use crate::editor::tab::{EditorTab, TabEvent};
use crate::workspace::TabKey;

/// O arquivo no cartão.
pub(super) struct FileCard {
    view: Entity<EditorTab>,
    path: PathBuf,
    /// Ocupa a área toda (os terminais somem até restaurar).
    pub(super) zoomed: bool,
    modified: bool,
    /// O arquivo pedido enquanto este perguntava se descarta a mudança.
    next: Option<PathBuf>,
    _sub: Subscription,
}

impl Root {
    /// Abre `path` no cartão (o mesmo arquivo: só foca). Com mudança não
    /// salva no atual, o editor pergunta e o novo abre depois.
    pub(super) fn open_file_card(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel.side = Side::File;
        if let Some(card) = &mut self.panel.file_card {
            if card.path == path {
                let focus = card.view.focus_handle(cx);
                window.focus(&focus, cx);
                return cx.notify();
            }
            if card.modified {
                card.next = Some(path);
                card.view.update(cx, EditorTab::request_close);
                return cx.notify();
            }
        }
        let mono = self.font.family.clone();
        let file = path.clone();
        let view = cx.new(|cx| EditorTab::new(file, None, false, mono, window, cx));
        let sub = cx.subscribe_in(&view, window, |r, _, e: &TabEvent, window, cx| {
            r.on_file_card_event(e, window, cx);
        });
        let zoomed = self.panel.file_card.as_ref().is_some_and(|c| c.zoomed);
        self.panel.file_card = Some(FileCard {
            view,
            path: path.clone(),
            zoomed,
            modified: false,
            next: None,
            _sub: sub,
        });
        self.mark_file(Some(path), cx);
        cx.notify();
    }

    fn on_file_card_event(&mut self, e: &TabEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e {
            TabEvent::Modified(m) => {
                if let Some(card) = &mut self.panel.file_card {
                    card.modified = *m;
                }
            }
            TabEvent::Close => {
                let next = self.panel.file_card.take().and_then(|c| c.next);
                self.mark_file(None, cx);
                if let Some(next) = next {
                    self.open_file_card(next, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// O × do cartão: fecha (com mudança não salva, o editor pergunta).
    pub(super) fn close_file_card(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(card) = &mut self.panel.file_card {
            card.next = None;
            card.view.update(cx, EditorTab::request_close);
        }
        self.panel.side = Side::Diff;
    }

    /// O botão de pasta do cabeçalho do painel: abre a aba Arquivos na
    /// pasta dele; com ela já aberta, esconde o painel direito.
    pub(super) fn open_files_for(
        &mut self,
        key: &TabKey,
        block: &BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let files = self
            .panel
            .view
            .as_ref()
            .is_some_and(|v| v.read(cx).tab() == PanelTab::Files);
        let focused = self.active.as_ref() == Some(key)
            && self.ws.tab(key).and_then(|t| t.block.as_ref()) == Some(block);
        if self.panel.open && files && focused {
            return self.toggle_panel(window, cx);
        }
        self.click_pane(key, block, cx);
        let view = self.ensure_panel(window, cx);
        self.panel.open = true;
        view.update(cx, |p, cx| p.set_tab(PanelTab::Files, window, cx));
        cx.notify();
    }

    /// Fechar o app com o cartão não salvo (uma nota, um arquivo): mostra
    /// o cartão e a pergunta do editor; `true` se perguntou.
    pub(super) fn ask_dirty_file_card(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(card) = self.panel.file_card.as_mut().filter(|c| c.modified) else {
            return false;
        };
        card.next = None;
        card.view.update(cx, EditorTab::request_close);
        self.panel.side = Side::File;
        cx.notify();
        true
    }

    /// O caminho do arquivo no cartão, se há um.
    pub(super) fn file_card_path(&self) -> Option<&Path> {
        self.panel.file_card.as_ref().map(|c| c.path.as_path())
    }

    /// O arquivo `path` sumiu (nota apagada): fecha o cartão sem perguntar.
    pub(super) fn drop_file_card(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.file_card_path() == Some(path) {
            self.panel.file_card = None;
            self.panel.side = Side::Diff;
            self.mark_file(None, cx);
            cx.notify();
        }
    }

    /// O arquivo do cartão, se há um.
    pub(super) fn shown_file(&self, _: &mut Context<Self>) -> Option<Shown> {
        let card = self.panel.file_card.as_ref()?;
        Some(Shown::file(
            card.view.clone().into_any_element(),
            card.path.to_string_lossy().into_owned(),
            card.zoomed,
            card.modified,
        ))
    }

    /// Marca na aba Arquivos o arquivo aberto no cartão.
    fn mark_file(&self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        let files = self
            .panel
            .view
            .as_ref()
            .and_then(|v| v.read(cx).files().cloned());
        if let Some(files) = files {
            files.update(cx, |f, cx| f.set_selected(path, cx));
        }
    }
}
