//! Busca global (Ctrl+Shift+K): flutuante de vidro com
//! `exodus_core::search` sobre as abas e sessões de todos os hosts.
//! Digitar filtra, ↑/↓ escolhe, Enter abre (foca a aba), Esc fecha.
//! Campo simples, sem IME (texto confirmado pelo teclado).

use exodus_core::search::{Hit, Index};
use gpui::{
    Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::Root;
use super::menu::float_panel;
use super::rows;
use super::theme::{self, HOVER, SELECTED, TEXT_DIM};
use crate::workspace::TabKey;
use crate::workspace::find::{self, Target};

/// Quantos resultados mostrar.
const LIMIT: usize = 8;

/// Estado do flutuante aberto.
pub(super) struct Search {
    query: String,
    index: Index,
    hits: Vec<Hit>,
    selected: usize,
    focus: FocusHandle,
}

impl Search {
    fn refresh(&mut self) {
        self.hits = self.index.search(&self.query, LIMIT).tabs_and_sessions;
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }
}

impl Root {
    /// Abre ou fecha a busca.
    pub(super) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_some() {
            return self.close_search(window, cx);
        }
        self.menu = false;
        let mut search = Search {
            query: String::new(),
            index: find::index(&self.ws),
            hits: Vec::new(),
            selected: 0,
            focus: cx.focus_handle(),
        };
        search.refresh();
        window.focus(&search.focus, cx);
        self.search = Some(search);
        cx.notify();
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
                search.selected = (search.selected + 1).min(search.hits.len().saturating_sub(1));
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

    /// O flutuante.
    pub(super) fn search_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let Some(search) = &self.search else {
            return div().into_any_element();
        };
        let query = if search.query.is_empty() {
            div()
                .text_color(theme::color(TEXT_DIM))
                .child("Buscar abas e sessões")
        } else {
            div().child(format!("{}▏", search.query))
        };
        let mut rows = Vec::new();
        for (i, hit) in search.hits.iter().enumerate() {
            rows.push(self.hit_row(i, hit, i == search.selected, cx));
        }
        let panel = float_panel()
            .w(px(520.0))
            .p(px(6.0))
            .text_size(px(13.0))
            .track_focus(&search.focus)
            .on_key_down(cx.listener(Self::on_search_key))
            .child(
                div()
                    .h(px(36.0))
                    .px(px(10.0))
                    .flex()
                    .items_center()
                    .child(query),
            )
            .child(div().h(px(1.0)).bg(theme::color(theme::FLOAT_BORDER)))
            .children(rows)
            .when(search.hits.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(10.0))
                        .text_color(theme::color(TEXT_DIM))
                        .child("nada encontrado"),
                )
            });
        div()
            .id("search-backdrop")
            .absolute()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(70.0))
            .on_click(cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .child(
                div()
                    .id("search-panel")
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(panel),
            )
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
                    tab.map(|t| rows::tab_line(t, now).into_any_element()),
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
                    Some(div().child(format!("sessão {label}")).into_any_element()),
                    self.ws.host(&host).map(|h| h.label.clone()),
                )
            }
            None => (None, None),
        };
        div()
            .id(("hit", i))
            .h(px(32.0))
            .px(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(6.0))
            .when(selected, |d| d.bg(theme::color(SELECTED)))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_hit(i, window, cx)))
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
