//! O arquivo aberto pela aba Arquivos no cartão ao lado dos terminais
//! (dono, 2026-12-16: "no mesmo padrão do diff"). É o editor de sempre
//! (`EditorTab`: realce, Ctrl+S, aviso de mudança no disco), só que num
//! cartão em vez de numa aba. Trocar de arquivo ou fechar com mudança não
//! salva pergunta antes, pelo aviso do próprio editor.

use std::path::{Path, PathBuf};

use crate::workspace::dock::App;
use exodus_proto::BlockId;
use gpui::{AppContext, Context, Entity, Focusable, IntoElement, Subscription, Window};

use super::Root;
use super::diff_card::{Shown, Side};
use crate::editor::tab::{EditorTab, TabEvent};
use crate::terminal_view::path_hover::OpenFileCard;
use crate::workspace::TabKey;

/// O arquivo no cartão.
pub(super) struct FileCard {
    pub(super) view: Entity<EditorTab>,
    path: PathBuf,
    /// Ocupa a área toda (os terminais somem até restaurar).
    pub(super) zoomed: bool,
    modified: bool,
    /// O arquivo pedido enquanto este perguntava se descarta a mudança.
    next: Option<(PathBuf, Option<(u32, u32)>)>,
    _sub: Subscription,
}

impl Root {
    /// Abre `path` no cartão (o mesmo arquivo: só foca), na linha e
    /// coluna `at` se vier. Com mudança não salva no atual, o editor
    /// pergunta e o novo abre depois.
    pub(super) fn open_file_card(
        &mut self,
        path: PathBuf,
        at: Option<(u32, u32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.panel.side = Side::File;
        if let Some(card) = &mut self.panel.file_card {
            if card.path == path {
                if let Some((l, c)) = at {
                    card.view.update(cx, |v, cx| v.goto(l, c, window, cx));
                }
                let focus = card.view.focus_handle(cx);
                window.focus(&focus, cx);
                return cx.notify();
            }
            if card.modified {
                card.next = Some((path, at));
                card.view.update(cx, EditorTab::request_close);
                return cx.notify();
            }
        }
        let mono = self.font.family.clone();
        let file = path.clone();
        let view = cx.new(|cx| EditorTab::new(file, at, false, mono, window, cx));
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
        // Abriu, já dá para digitar: o foco vai ao texto quando ele chega.
        if let Some(card) = &self.panel.file_card {
            let focus = card.view.focus_handle(cx);
            window.focus(&focus, cx);
        }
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
            TabEvent::Reveal(dir) => self.reveal_dir(dir, cx),
            TabEvent::Close => {
                let next = self.panel.file_card.take().and_then(|c| c.next);
                self.mark_file(None, cx);
                if let Some(next) = next {
                    self.open_file_card(next.0, next.1, window, cx);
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

    /// O botão de pasta do cabeçalho do painel: abre Arquivos ao lado
    /// dele, na pasta dele; com Arquivos já seguindo esse painel, fecha.
    pub(super) fn open_files_for(
        &mut self,
        key: &TabKey,
        block: &BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self.active.as_ref() == Some(key)
            && self.ws.tab(key).and_then(|t| t.block.as_ref()) == Some(block);
        self.click_pane(key, block, cx);
        self.toggle_app_at(App::Files, block, focused, window, cx);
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
    /// Compara o arquivo do cartão com `other` (o diff abre no cartão).
    pub(super) fn compare_in_card(
        &mut self,
        other: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = &self.panel.file_card else {
            return;
        };
        self.panel.side = Side::File;
        let with = crate::editor::compare::CompareWith::File(other);
        card.view
            .update(cx, |v, cx| v.compare_with(with, window, cx));
        cx.notify();
    }

    /// Uma pasta do caminho do editor foi clicada: com a aba Arquivos
    /// aberta e a pasta dentro dela, mostra lá; senão, no gerenciador de
    /// arquivos do sistema.
    pub(super) fn reveal_dir(&mut self, dir: &std::path::Path, cx: &mut Context<Self>) {
        let open = self
            .active
            .as_ref()
            .and_then(|k| self.dock(k))
            .is_some_and(|d| d.has(App::Files));
        let files = self
            .panel
            .view
            .as_ref()
            .and_then(|v| v.read(cx).files().cloned());
        let shown = open && files.is_some_and(|f| f.update(cx, |f, cx| f.reveal_path(dir, cx)));
        if !shown {
            cx.open_with_system(dir);
        }
    }

    /// Mostra o arquivo na aba Arquivos (abre o app se preciso).
    pub(super) fn reveal_in_files(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_app(App::Files, window, cx);
        let Some(view) = self.panel.view.clone() else {
            return;
        };
        let files = view.update(cx, |p, cx| p.files_now(window, cx));
        files.update(cx, |f, cx| f.set_selected(Some(path), cx));
    }

    fn mark_file(&self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        // O menu do caminho no terminal oferece comparar com este.
        cx.set_global(OpenFileCard(path.is_some()));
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
