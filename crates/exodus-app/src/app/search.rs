//! Busca global (Ctrl+K; dono, 2026-12-26: no formato da paleta do Rex no
//! celular): um modal que acha abas, sessões e notas, roda comandos e
//! muda configurações. Campo vazio mostra os comandos principais; `›`
//! abre um subnível no mesmo modal (sessões, hosts, temas, idioma…).
//!
//! - ↑/↓ escolhe, Enter faz, Esc volta do subnível ou fecha; Backspace
//!   com o campo vazio também volta.
//! - Chave de liga/desliga troca ali mesmo, sem fechar.
//! - Nos temas, a seleção já mostra o tema (prévia sem gravar); Enter
//!   grava, sair desfaz.
//!
//! Linhas: `search_list.rs`; catálogo: `search_catalog.rs`; o que cada
//! linha faz: `search_run.rs`; desenho: `search_view.rs`.

use std::collections::HashMap;

use exodus_core::config::Config;
use exodus_core::search::{Index, ItemKind};
use gpui::{AppContext, Context, FocusHandle, KeyDownEvent, ScrollHandle, Task, Window};

use super::Root;
use super::search_catalog;
use super::search_list::{Line, Pick, Row, Sub};
use crate::notes::index::{NoteInfo, search_items};
use crate::settings::edit::apply;
use crate::workspace::find;

/// Itens das notas e título/prévia de cada uma (de `search_items`).
type NotesFound = (Vec<exodus_core::search::Item>, HashMap<String, NoteInfo>);

/// Um subnível aberto e o que havia na raiz (para voltar igual).
pub(super) struct Level {
    pub sub: Sub,
    saved_query: String,
    saved_selected: usize,
}

/// Estado do modal aberto.
pub(super) struct Search {
    pub query: String,
    pub index: Index,
    pub note_info: HashMap<String, NoteInfo>,
    pub level: Option<Level>,
    /// Famílias mono instaladas (lidas no fundo ao abrir "Fonte").
    pub fonts: Option<Vec<String>>,
    /// Entre as linhas que se escolhem (sem os títulos).
    pub selected: usize,
    pub focus: FocusHandle,
    pub scroll: ScrollHandle,
    /// Fase do pisca do cursor ([`super::search_caret`]).
    pub caret: crate::blink::Phase,
    _blink_task: Task<()>,
    _notes_task: Option<Task<()>>,
    _fonts_task: Option<Task<()>>,
    /// Os arquivos do projeto ("Abrir arquivo"), lidos no fundo.
    pub quick: Option<super::search_files::QuickFiles>,
    pub quick_task: Option<Task<()>>,
}

/// As linhas que se escolhem, na ordem.
pub(super) fn rows(lines: &[Line]) -> impl Iterator<Item = &Row> {
    lines.iter().filter_map(|l| match l {
        Line::Row(r) => Some(r),
        Line::Title(_) => None,
    })
}

impl Root {
    /// Abre ou fecha a busca.
    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return self.close_search(window, cx);
        }
        let mut index = find::index(&self.ws);
        let actions = search_catalog::COMMANDS
            .iter()
            .map(|e| search_catalog::item(e, false))
            .chain(
                search_catalog::SETTINGS
                    .iter()
                    .map(|e| search_catalog::item(e, true)),
            );
        index.replace_kind(ItemKind::Command, actions.collect());
        let dir = self.live.read(cx).store().paths().map(|p| p.notes_dir());
        let notes_task = dir.map(|dir| {
            cx.spawn(async move |this, cx| {
                let found = cx.background_spawn(async move { search_items(&dir) }).await;
                let _ = this.update(cx, |root, cx| root.notes_loaded(found, cx));
            })
        });
        let search = Search {
            query: String::new(),
            index,
            note_info: HashMap::new(),
            level: None,
            fonts: None,
            selected: 0,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            caret: crate::blink::Phase::new(std::time::Instant::now()),
            _blink_task: Self::start_search_blink(cx),
            _notes_task: notes_task,
            _fonts_task: None,
            quick: None,
            quick_task: None,
        };
        window.focus(&search.focus, cx);
        self.search = Some(search);
        cx.notify();
    }

    /// As notas lidas no fundo chegaram: entram no índice e na lista.
    fn notes_loaded(&mut self, found: NotesFound, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        let (items, info) = found;
        search.index.replace_kind(ItemKind::Note, items);
        search.note_info = info;
        cx.notify();
    }

    /// Antes de desenhar: foco no diálogo recém-aberto e na busca.
    pub(super) fn focus_modals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_confirm(window, cx);
        self.keep_search_focus(window, cx);
        self.keep_welcome_focus(window, cx);
    }

    /// A busca é modal: se algo levar o foco com ela aberta, ele volta.
    fn keep_search_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(s) = &self.search
            && self.confirm.is_none()
            && self.settings.is_none()
            && !s.focus.is_focused(window)
        {
            tracing::warn!("busca perdeu o foco; foco de volta nela");
            window.focus(&s.focus, cx);
        }
    }

    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.end_preview(cx);
        match self.active_view() {
            Some(view) => window.focus(&view.focus_handle(cx), cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    /// As linhas de agora (calculadas na hora: o estado das chaves e os
    /// valores em uso mudam por fora).
    pub(super) fn search_now(&self, cx: &gpui::App) -> Vec<Line> {
        self.search
            .as_ref()
            .map(|s| self.search_lines(s, cx))
            .unwrap_or_default()
    }

    pub(super) fn on_search_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let k = &e.keystroke;
        let empty = self.search.as_ref().is_none_or(|s| s.query.is_empty());
        let in_sub = self.search.as_ref().is_some_and(|s| s.level.is_some());
        match k.key.as_str() {
            "escape" if in_sub => self.leave_sub(cx),
            "escape" => return self.close_search(window, cx),
            "backspace" if empty && in_sub => self.leave_sub(cx),
            "enter" => {
                let selected = self.search.as_ref().map_or(0, |s| s.selected);
                return self.run_row(selected, window, cx);
            }
            "up" => self.move_selection(-1, cx),
            "down" => self.move_selection(1, cx),
            _ => self.type_key(k, cx),
        }
        self.restart_search_caret();
        cx.notify();
    }

    fn type_key(&mut self, k: &gpui::Keystroke, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if k.key == "backspace" {
            search.query.pop();
        } else if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return;
        } else if let Some(text) = &k.key_char {
            search.query.push_str(text);
        } else {
            return;
        }
        search.selected = 0;
        search.scroll.scroll_to_item(0);
        self.follow_selection(cx);
    }

    /// Sobe ou desce a seleção (sem passar das pontas).
    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let lines = self.search_now(cx);
        let total = rows(&lines).count();
        let Some(search) = self.search.as_mut() else {
            return;
        };
        let max = total.saturating_sub(1);
        search.selected = search.selected.saturating_add_signed(delta).min(max);
        if let Some(at) = line_of(&lines, search.selected) {
            search.scroll.scroll_to_item(at);
        }
        self.follow_selection(cx);
    }

    /// Abre o subnível.
    pub(super) fn enter_sub(&mut self, sub: Sub, cx: &mut Context<Self>) {
        if sub == Sub::Files {
            self.load_quick_files(cx);
        }
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if sub == Sub::Font && search.fonts.is_none() {
            search._fonts_task = Some(cx.spawn(async move |this, cx| {
                let fonts = cx
                    .background_spawn(async { crate::settings::window::pages::mono_families() })
                    .await;
                let _ = this.update(cx, |r, cx| {
                    if let Some(s) = r.search.as_mut() {
                        s.fonts = Some(fonts);
                    }
                    cx.notify();
                });
            }));
        }
        let saved_query = std::mem::take(&mut search.query);
        let saved_selected = search.selected;
        // Começa na opção em uso.
        search.level = Some(Level {
            sub,
            saved_query,
            saved_selected,
        });
        let lines = self.search_now(cx);
        let current = rows(&lines).position(|r| r.mark == super::search_list::Mark::Current);
        if let Some(search) = self.search.as_mut() {
            search.selected = current.unwrap_or(0);
            if let Some(at) = line_of(&lines, search.selected) {
                search.scroll.scroll_to_item(at);
            }
        }
        self.follow_selection(cx);
        cx.notify();
    }

    /// Volta à raiz como estava.
    fn leave_sub(&mut self, cx: &mut Context<Self>) {
        let Some(search) = self.search.as_mut() else {
            return;
        };
        if let Some(level) = search.level.take() {
            search.query = level.saved_query;
            search.selected = level.saved_selected;
        }
        self.end_preview(cx);
    }

    /// Nos temas, a seleção vira prévia; fora deles, nada de prévia.
    fn follow_selection(&mut self, cx: &mut Context<Self>) {
        let themes = self
            .search
            .as_ref()
            .is_some_and(|s| s.level.as_ref().is_some_and(|l| l.sub == Sub::Themes));
        if !themes {
            return self.end_preview(cx);
        }
        let lines = self.search_now(cx);
        let selected = self.search.as_ref().map_or(0, |s| s.selected);
        let edit = rows(&lines).nth(selected).and_then(|r| match &r.pick {
            Pick::Edit(e) => Some(e.clone()),
            _ => None,
        });
        self.live.update(cx, |live, cx| {
            live.preview(edit.map(|e| move |c: &mut Config| apply(&e, c)), cx);
        });
    }

    /// Tira a prévia do tema (volta ao gravado).
    pub(super) fn end_preview(&mut self, cx: &mut Context<Self>) {
        self.live
            .update(cx, |live, cx| live.preview(None::<fn(&mut Config)>, cx));
    }
}

/// A posição na lista (com títulos) da `n`-ésima linha que se escolhe.
fn line_of(lines: &[Line], n: usize) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, l)| matches!(l, Line::Row(_)))
        .nth(n)
        .map(|(i, _)| i)
}
