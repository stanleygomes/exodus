//! Busca global (Ctrl+K): flutuante modal de vidro com
//! `exodus_core::search` sobre abas, sessões e notas (lidas numa thread de
//! fundo; entram na lista quando chegam). Digitar filtra, ↑/↓ escolhe,
//! Enter abre, Esc fecha. Campo simples, sem IME.

use crate::press::Press;
use std::collections::HashMap;

use exodus_core::search::{Hit, Index, ItemKind};
use gpui::{
    AppContext, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::menu::float_panel;
use super::rows;
use super::search_field::{group_title, query_row};
use super::theme::{self, HOVER, SELECTED, TEXT_DIM};
use crate::motion::MotionExt as _;
use crate::notes::index::{NoteInfo, search_items};
use crate::workspace::TabKey;
use crate::workspace::find::{self, Target};

/// Itens das notas e título/prévia de cada uma (de `search_items`).
type NotesFound = (Vec<exodus_core::search::Item>, HashMap<String, NoteInfo>);

/// Quantos resultados mostrar.
const LIMIT: usize = 8;

/// Estado do flutuante aberto.
pub(super) struct Search {
    query: String,
    index: Index,
    hits: Vec<Hit>,
    /// Grupo t!("search.group_notes") (depois das abas na lista e na seleção).
    notes: Vec<Hit>,
    note_info: HashMap<String, NoteInfo>,
    selected: usize,
    focus: FocusHandle,
    /// Leitura das notas em andamento (fechar a busca a cancela).
    _notes_task: Option<Task<()>>,
}

impl Search {
    fn refresh(&mut self) {
        let results = self.index.search(&self.query, LIMIT);
        self.hits = results.tabs_and_sessions;
        self.notes = results.notes;
        self.selected = self.selected.min(self.total().saturating_sub(1));
    }

    fn total(&self) -> usize {
        self.hits.len() + self.notes.len()
    }
}

impl Root {
    /// Abre ou fecha a busca.
    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return self.close_search(window, cx);
        }
        self.menu = false;
        let index = find::index(&self.ws);
        let dir = self.live.read(cx).store().paths().map(|p| p.notes_dir());
        let notes_task = dir.map(|dir| {
            cx.spawn(async move |this, cx| {
                let found = cx.background_spawn(async move { search_items(&dir) }).await;
                let _ = this.update(cx, |root, cx| root.notes_loaded(found, cx));
            })
        });
        let mut search = Search {
            query: String::new(),
            index,
            hits: Vec::new(),
            notes: Vec::new(),
            note_info: HashMap::new(),
            selected: 0,
            focus: cx.focus_handle(),
            _notes_task: notes_task,
        };
        search.refresh();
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
        search.refresh();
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

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        match self.active_view() {
            Some(view) => window.focus(&view.focus_handle(cx), cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn on_search_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let k = &e.keystroke;
        match k.key.as_str() {
            "escape" => return self.close_search(window, cx),
            "enter" => {
                let selected = self.search.as_ref().map_or(0, |s| s.selected);
                return self.open_hit(selected, window, cx);
            }
            _ => {}
        }
        let Some(search) = self.search.as_mut() else {
            return;
        };
        match k.key.as_str() {
            "up" => search.selected = search.selected.saturating_sub(1),
            "down" => {
                search.selected = (search.selected + 1).min(search.total().saturating_sub(1));
            }
            "backspace" => {
                search.query.pop();
                search.refresh();
            }
            _ if !(k.modifiers.control || k.modifiers.alt || k.modifiers.platform) => {
                if let Some(text) = &k.key_char {
                    search.query.push_str(text);
                    search.refresh();
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn open_hit(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.search.as_ref().and_then(|s| {
            let n = i.checked_sub(s.hits.len())?;
            s.notes.get(n).map(|h| h.id.clone())
        });
        if let Some(id) = note {
            self.close_search(window, cx);
            return self.open_note(&id, window, cx);
        }
        let target = self
            .search
            .as_ref()
            .and_then(|s| s.hits.get(i))
            .and_then(|h| Target::decode(&h.id));
        self.close_search(window, cx);
        let key = match target {
            Some(Target::Tab(key)) => Some(key),
            Some(Target::Session { host, session }) => self.session_entry(&host, &session),
            None => None,
        };
        if let Some(key) = key {
            self.activate(&key, window, cx);
        }
    }

    /// A aba que abre uma sessão: a ativa dela, ou a primeira.
    fn session_entry(&self, host: &str, session: &exodus_proto::SessionId) -> Option<TabKey> {
        let s = self.ws.session(host, session)?;
        let tabs = self.session_tabs(host, session);
        s.active_window
            .as_ref()
            .and_then(|w| tabs.iter().find(|k| k.window == *w))
            .or_else(|| tabs.first())
            .cloned()
    }

    /// Linhas dos resultados: abas e sessões, depois o grupo t!("search.group_notes").
    fn result_rows(&self, search: &Search, cx: &mut Context<Self>) -> Vec<gpui::AnyElement> {
        let mut rows = Vec::new();
        if !search.hits.is_empty() && !search.notes.is_empty() {
            rows.push(group_title(t!("search.group_tabs")));
        }
        for (i, hit) in search.hits.iter().enumerate() {
            let row = self.hit_row(i, hit, i == search.selected, cx);
            rows.push(row.into_any_element());
        }
        if !search.notes.is_empty() {
            rows.push(group_title(t!("search.group_notes")));
        }
        for (n, hit) in search.notes.iter().enumerate() {
            let i = search.hits.len() + n;
            let info = search.note_info.get(&hit.id);
            rows.push(note_row(i, info, i == search.selected, cx));
        }
        rows
    }

    /// O flutuante.
    pub(super) fn search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some(search) = &self.search else {
            return div().into_any_element();
        };
        let rows = self.result_rows(search, cx);
        let panel = float_panel()
            .w(px(560.0))
            .pb(px(6.0))
            .text_size(px(13.0))
            .track_focus(&search.focus)
            .on_key_down(cx.listener(Self::on_search_key))
            .child(query_row(&search.query))
            .child(div().h(px(1.0)).bg(theme::color(theme::FLOAT_BORDER)))
            .child(div().h(px(6.0)))
            .children(rows)
            .when(search.total() == 0, |d| {
                d.child(
                    div()
                        .py(px(14.0))
                        .flex()
                        .justify_center()
                        .text_color(theme::color(TEXT_DIM))
                        .child(t!("search.nothing")),
                )
            });
        div()
            .id("search-backdrop")
            // Sem isto o clique atravessava e chegava ao terminal de trás,
            // como nas Configurações (dono, 2026-12-16).
            .occlude()
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(70.0))
            // O véu das Configurações: o painel destaca do fundo (dono,
            // 2026-12-16).
            .rounded(px(self.corner))
            .bg(theme::color(super::confirm::scrim(theme::is_light())))
            // no-pointer: clicking outside the panel only closes it.
            .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .child(
                div()
                    .id("search-panel")
                    // no-pointer: only keeps the click inside the panel.
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(panel.pop_in("search-pop")),
            )
            .fade_in("search-veil", crate::motion::POP)
            .into_any_element()
    }

    fn hit_row(
        &self,
        i: usize,
        hit: &Hit,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (line, sub) = match Target::decode(&hit.id) {
            Some(Target::Tab(key)) => {
                let tab = self.ws.tab(&key);
                let session = self
                    .ws
                    .session(&key.host, &key.session)
                    .map(|s| s.label.clone());
                let now = self.ws.agent_now_ms();
                (
                    tab.map(|t| {
                        rows::tab_line(t, (now, false), "search-row".into(), None)
                            .into_any_element()
                    }),
                    session,
                )
            }
            Some(Target::Session { host, session }) => {
                let label = self
                    .ws
                    .session(&host, &session)
                    .map(|s| s.label.clone())
                    .unwrap_or_default();
                (
                    Some(
                        div()
                            .child(t!("search.session", label = label))
                            .into_any_element(),
                    ),
                    self.ws.host(&host).map(|h| h.label.clone()),
                )
            }
            None => (None, None),
        };
        div()
            .id(("hit", i))
            .mx(px(6.0))
            .h(px(34.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(6.0))
            .when(selected, |d| d.bg(theme::color(SELECTED)))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_press(cx.listener(move |this, _, window, cx| this.open_hit(i, window, cx)))
            .child(div().flex_1().min_w_0().flex().children(line))
            .children(sub.map(|s| {
                div()
                    .flex_none()
                    .text_size(px(11.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(s)
            }))
    }
}

fn note_row(
    i: usize,
    info: Option<&NoteInfo>,
    selected: bool,
    cx: &mut Context<Root>,
) -> gpui::AnyElement {
    let title = info.map(|n| n.title.clone()).unwrap_or_default();
    let preview = info.map(|n| n.preview.clone()).unwrap_or_default();
    div()
        .id(("hit", i))
        .mx(px(6.0))
        .h(px(34.0))
        .px(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .rounded(px(6.0))
        .when(selected, |d| d.bg(theme::color(SELECTED)))
        .hover(|s| s.bg(theme::color(HOVER)))
        .on_press(cx.listener(move |this, _, window, cx| this.open_hit(i, window, cx)))
        .child(
            div()
                .flex_none()
                .size(px(18.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    gpui::svg()
                        .data(super::chrome::icon::NOTE)
                        .size(px(15.0))
                        .text_color(theme::color(TEXT_DIM)),
                ),
        )
        .child(div().flex_none().max_w(px(220.0)).truncate().child(title))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(11.0))
                .text_color(theme::color(TEXT_DIM))
                .child(preview),
        )
        .into_any_element()
}
