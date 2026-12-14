//! Abas: um `TerminalView` por aba, criado na primeira visita e mantido
//! vivo enquanto estiver entre as [`MAX_LIVE_TERMINALS`] mais recentes
//! (cada `Term` com histórico custa ~11 MB). A aba que sai da lista solta
//! a vista e o `Term`; ao voltar, o stream reabre com snapshot (tela e
//! histórico recente vêm do Rex). Aba escondida não está na árvore de
//! elementos: não desenha, e o `notify` dela não redesenha a janela.

use std::time::Instant;

use exodus_proto::WindowId;
use gpui::{AnyView, App, AppContext, Context, Entity, FocusHandle, Focusable, Window};

use super::Root;
use crate::connection::Target;
use crate::editor::tab::EditorTab;
use crate::terminal_view::{Link, TerminalView};
use crate::workspace::order::{session_order, tab_order};
use crate::workspace::{TabKey, TabKind};

/// Quantas vistas de terminal ficam vivas (a ativa sempre fica).
pub const MAX_LIVE_TERMINALS: usize = 8;

/// Lista "mais recente por último" com limite.
#[derive(Debug)]
pub struct Lru<V> {
    items: Vec<(TabKey, V)>,
    cap: usize,
}

impl<V> Lru<V> {
    /// Lista vazia com limite `cap` (no mínimo 1).
    #[must_use]
    pub fn new(cap: usize) -> Self {
        Self {
            items: Vec::new(),
            cap: cap.max(1),
        }
    }

    /// O valor de `key`.
    #[must_use]
    pub fn get(&self, key: &TabKey) -> Option<&V> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Marca `key` como o mais recente.
    pub fn touch(&mut self, key: &TabKey) {
        if let Some(i) = self.items.iter().position(|(k, _)| k == key) {
            let item = self.items.remove(i);
            self.items.push(item);
        }
    }

    /// Põe `key` como o mais recente; devolve o que saiu pelo limite.
    pub fn insert(&mut self, key: TabKey, value: V) -> Vec<(TabKey, V)> {
        self.items.retain(|(k, _)| *k != key);
        self.items.push((key, value));
        let extra = self.items.len().saturating_sub(self.cap);
        self.items.drain(..extra).collect()
    }

    /// Fica só com o que `keep` aceita.
    pub fn retain(&mut self, mut keep: impl FnMut(&TabKey, &V) -> bool) {
        self.items.retain(|(k, v)| keep(k, v));
    }

    /// Itens, do mais antigo ao mais recente.
    pub fn iter(&self) -> impl Iterator<Item = (&TabKey, &V)> {
        self.items.iter().map(|(k, v)| (k, v))
    }

    /// Quantos itens.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Vazia?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// A vista de uma aba viva: terminal do Rex ou editor local.
#[derive(Clone)]
pub enum TabView {
    /// Terminal do Rex.
    Terminal(Entity<TerminalView>),
    /// Editor de arquivo (M12).
    Editor(Entity<EditorTab>),
}

impl TabView {
    /// Quem recebe o teclado.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Self::Terminal(v) => v.focus_handle(cx),
            Self::Editor(v) => v.focus_handle(cx),
        }
    }

    /// A vista de terminal, se for uma.
    #[must_use]
    pub fn terminal(&self) -> Option<&Entity<TerminalView>> {
        match self {
            Self::Terminal(v) => Some(v),
            Self::Editor(_) => None,
        }
    }

    /// Para pôr na árvore de elementos.
    #[must_use]
    pub fn any_view(&self) -> AnyView {
        match self {
            Self::Terminal(v) => v.clone().into(),
            Self::Editor(v) => v.clone().into(),
        }
    }
}

impl Root {
    /// Mostra a aba `key` (cria a vista se preciso) e passa o foco a ela.
    pub(super) fn activate(&mut self, key: &TabKey, window: &mut Window, cx: &mut Context<Self>) {
        let started = Instant::now();
        let Some(view) = self.view_for(key, window, cx) else {
            return;
        };
        self.views.touch(key);
        self.active = Some(key.clone());
        window.focus(&view.focus_handle(cx), cx);
        self.ws.mark_seen(key);
        self.watch_hidden(cx);
        let live = self.views.len();
        cx.on_next_frame(window, move |_, _, _| {
            let us = started.elapsed().as_micros();
            tracing::info!(us, live, "troca de aba");
        });
        cx.notify();
    }

    /// A vista viva da aba, ou uma nova (terminal: só se tiver bloco; a
    /// vista velha de outro bloco é trocada).
    fn view_for(
        &mut self,
        key: &TabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<TabView> {
        let tab = self.ws.tab(key)?;
        match &tab.kind {
            TabKind::Editor { path, .. } => {
                let path = path.clone();
                self.editor_view(key, &path, window, cx)
                    .map(TabView::Editor)
            }
            TabKind::Terminal => {
                let block = tab.block.clone()?;
                let stale = self
                    .views
                    .get(key)
                    .and_then(TabView::terminal)
                    .is_some_and(|v| v.read(cx).shared_target().is_none_or(|t| t.block != block));
                if stale {
                    self.views.retain(|k, _| k != key);
                }
                match self.views.get(key) {
                    Some(v) => Some(v.clone()),
                    None => self
                        .create_view(key, block, window, cx)
                        .map(TabView::Terminal),
                }
            }
        }
    }

    fn create_view(
        &mut self,
        key: &TabKey,
        block: exodus_proto::BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalView>> {
        let control = self.control(&key.host)?;
        let label = self
            .ws
            .session(&key.host, &key.session)
            .map(|s| s.label.clone())
            .unwrap_or_default();
        let term = self.new_term()?;
        let target = Target {
            session: key.session.clone(),
            block,
            label,
        };
        let font = self.font.clone();
        let link = Link { control, target };
        let view = cx.new(|cx| TerminalView::new_shared(term, link, font, window, cx));
        let k = key.clone();
        cx.subscribe_in(&view, window, move |r, _, e, window, cx| {
            r.on_path_event(&k, e, window, cx);
        })
        .detach();
        cx.subscribe(&view, |r, _, _: &crate::terminal_view::Busy, cx| {
            r.watch_hidden(cx);
        })
        .detach();
        cx.subscribe(
            &view,
            |_, _, _: &crate::terminal_view::StatusChanged, cx| {
                cx.notify();
            },
        )
        .detach();
        let dropped = self
            .views
            .insert(key.clone(), TabView::Terminal(view.clone()))
            .len();
        tracing::debug!(dropped, live = self.views.len(), "vista de terminal criada");
        if let Some(cfg) = self.bench.take() {
            crate::bench::start(cfg, &view, window.window_handle(), cx);
        }
        Some(view)
    }

    /// Motor de terminal novo; erro vira texto no cartão.
    fn new_term(&mut self) -> Option<exodus_term::Term> {
        match TerminalView::new_term() {
            Ok(term) => Some(term),
            Err(e) => {
                tracing::error!(error = %e, "terminal não criou");
                self.view_error = Some(format!("{e:#}").into());
                None
            }
        }
    }

    /// A vista da aba ativa.
    pub(super) fn active_view(&self) -> Option<TabView> {
        let key = self.active.as_ref()?;
        self.views
            .get(key)
            .cloned()
            .or_else(|| self.editors.view(key).cloned().map(TabView::Editor))
    }

    /// Abas da sessão de `key` na ordem da tela.
    pub(super) fn session_tabs(
        &self,
        host: &str,
        session: &exodus_proto::SessionId,
    ) -> Vec<TabKey> {
        let Some(s) = self.ws.session(host, session) else {
            return Vec::new();
        };
        tab_order(s, self.prefs.tabs)
            .into_iter()
            .map(|i| TabKey {
                host: host.to_owned(),
                session: session.clone(),
                window: s.tabs[i].window.clone(),
            })
            .collect()
    }

    /// Próxima (`delta` = 1) ou anterior (-1) aba da sessão ativa, em volta.
    pub(super) fn cycle(&mut self, delta: isize) {
        let Some(active) = self.active.clone() else {
            return;
        };
        let tabs = self.session_tabs(&active.host, &active.session);
        let Some(pos) = tabs.iter().position(|k| *k == active) else {
            return;
        };
        let len = tabs.len() as isize;
        let next = (pos as isize + delta).rem_euclid(len) as usize;
        self.want = tabs.get(next).cloned();
    }

    /// A aba `n` (1..=9) da sessão ativa.
    pub(super) fn goto(&mut self, n: u8) {
        let Some(active) = self.active.clone() else {
            return;
        };
        let tabs = self.session_tabs(&active.host, &active.session);
        if let Some(key) = tabs.get(usize::from(n.saturating_sub(1))) {
            self.want = Some(key.clone());
        }
    }

    /// A aba vizinha de `key` na sessão (a seguinte, senão a anterior).
    pub(super) fn neighbor(&self, key: &TabKey) -> Option<TabKey> {
        let tabs = self.session_tabs(&key.host, &key.session);
        let pos = tabs.iter().position(|k| k == key)?;
        tabs.get(pos + 1)
            .or_else(|| pos.checked_sub(1).and_then(|p| tabs.get(p)))
            .cloned()
    }

    /// Depois de mudar o modelo: solta vistas de abas que sumiram, escolhe
    /// outra aba se a ativa sumiu, foca a aba esperada quando ela chega.
    pub(super) fn model_changed(&mut self, cx: &mut Context<Self>) {
        self.restore_editors();
        self.sync_agent_titles(cx);
        let (ws, active) = (&self.ws, self.active.as_ref());
        // Host recolhido segue conectado, mas sem streams de terminal: só
        // a aba na tela fica viva.
        self.views.retain(|k, _| {
            ws.tab(k).is_some()
                && (active == Some(k) || !ws.host(&k.host).is_some_and(|h| h.collapsed))
        });
        if let Some(active) = self.active.clone()
            && self.ws.tab(&active).is_none()
        {
            self.active = None;
            if self.want.is_none() {
                self.want = self.fallback.take();
            }
        }
        if let Some(p) = self.pending.clone()
            && self.tab_ready(&p)
        {
            self.pending = None;
            self.want = Some(p);
        }
        if self.active.is_none() && self.want.is_none() {
            self.want = self.initial_tab();
        }
        if self.window_active
            && let Some(active) = self.active.clone()
        {
            self.ws.mark_seen(&active);
        }
        self.agents_changed(cx);
        cx.notify();
    }

    /// A primeira aba a mostrar: a da sessão pedida (`--session`) ou da
    /// primeira sessão; a aba ativa dela no server, ou a primeira.
    pub(super) fn initial_tab(&self) -> Option<TabKey> {
        let host = self.ws.hosts.first()?;
        let wanted = self.initial.as_deref();
        let session = match wanted {
            Some(w) => host
                .sessions
                .iter()
                .find(|s| s.id.as_str() == w || s.label == w)?,
            None => session_order(host, &self.prefs)
                .into_iter()
                .map(|i| &host.sessions[i])
                .find(|s| !s.tabs.is_empty())?,
        };
        let window: WindowId = session
            .active_window
            .clone()
            .filter(|w| session.tabs.iter().any(|t| t.window == *w))
            .or_else(|| {
                self.session_tabs(&host.id, &session.id)
                    .first()
                    .map(|k| k.window.clone())
            })?;
        let key = TabKey {
            host: host.id.clone(),
            session: session.id.clone(),
            window,
        };
        self.tab_ready(&key).then_some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(n: u8) -> TabKey {
        TabKey {
            host: "local".into(),
            session: exodus_proto::SessionId("session:a".into()),
            window: WindowId(format!("window:{n}")),
        }
    }

    #[test]
    fn lru_solta_o_mais_antigo_e_toque_renova() {
        let mut lru = Lru::new(2);
        assert!(lru.insert(k(1), 1).is_empty());
        assert!(lru.insert(k(2), 2).is_empty());
        lru.touch(&k(1));
        let out = lru.insert(k(3), 3);
        assert_eq!(out, vec![(k(2), 2)]);
        assert_eq!(lru.len(), 2);
        assert!(lru.get(&k(1)).is_some() && lru.get(&k(2)).is_none());
        lru.retain(|key, _| *key != k(1));
        assert_eq!(lru.iter().map(|(_, v)| *v).collect::<Vec<_>>(), vec![3]);
    }
}
