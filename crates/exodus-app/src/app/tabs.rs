//! Abas: as vistas dos painéis da aba na tela (`live.rs`), criadas na
//! primeira visita. Aba escondida não está na árvore de elementos: não
//! desenha, e o `notify` dela não redesenha a janela.

use std::time::Instant;

use exodus_proto::{BlockId, WindowId};
use gpui::{AppContext, Context, Entity, Window};

use super::Root;
use super::live::{PaneKey, TabView};
use crate::connection::Target;
use crate::terminal_view::{Link, TerminalView};
use crate::workspace::{TabKey, TabKind, Workspace};

impl Root {
    /// Mostra a aba `key` (cria as vistas dos painéis se preciso) e passa
    /// o foco ao painel focado.
    pub(super) fn activate(&mut self, key: &TabKey, window: &mut Window, cx: &mut Context<Self>) {
        let started = Instant::now();
        self.active = Some(key.clone());
        self.moses.empty = false;
        // O foco vai para o terminal da aba, não para um app.
        self.panel.focused = None;
        let Some(view) = self.view_for(key, window, cx) else {
            return;
        };
        self.ensure_pane_views(window, cx);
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

    /// A vista do painel focado da aba, ou uma nova (terminal: só se
    /// tiver bloco).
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
                self.pane_view(key, block, window, cx)
                    .map(TabView::Terminal)
            }
        }
    }

    /// A vista viva do painel `block` da aba `key`, ou uma nova.
    pub(super) fn pane_view(
        &mut self,
        key: &TabKey,
        block: BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalView>> {
        let pk = PaneKey::new(key, Some(&block));
        if let Some(v) = self.views.get(&pk).and_then(TabView::terminal) {
            let v = v.clone();
            self.views.touch(&pk);
            return Some(v);
        }
        self.create_view(key, block, window, cx)
    }

    fn create_view(
        &mut self,
        key: &TabKey,
        block: BlockId,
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
        let pk = PaneKey::new(key, Some(&block));
        let target = Target {
            session: key.session.clone(),
            block,
            label,
        };
        let font = self.font.clone();
        let link = Link { control, target };
        let view = cx.new(|cx| TerminalView::new_shared(term, link, font, window, cx));
        self.subscribe_view(key, &view, window, cx);
        let active = self.active.clone();
        let dropped = self
            .views
            .insert(pk, TabView::Terminal(view.clone()), |k| {
                active.as_ref() == Some(&k.tab)
            })
            .len();
        tracing::debug!(dropped, live = self.views.len(), "vista de terminal criada");
        if let Some(cfg) = self.bench.take() {
            crate::bench::start(cfg, &view, window.window_handle(), cx);
        }
        Some(view)
    }

    fn subscribe_view(
        &self,
        key: &TabKey,
        view: &Entity<TerminalView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let k = key.clone();
        cx.subscribe_in(view, window, move |r, _, e, window, cx| {
            r.on_path_event(&k, e, window, cx);
        })
        .detach();
        cx.subscribe(view, |r, _, _: &crate::terminal_view::Busy, cx| {
            r.watch_hidden(cx);
        })
        .detach();
        cx.subscribe(view, |_, _, _: &crate::terminal_view::StatusChanged, cx| {
            cx.notify();
        })
        .detach();
        cx.subscribe(view, |r, _, e: &crate::terminal_view::UploadFailed, cx| {
            r.notice_upload(e, cx);
        })
        .detach();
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

    /// A vista do painel focado da aba ativa.
    pub(super) fn active_view(&self) -> Option<TabView> {
        self.tab_view(self.active.as_ref()?)
    }

    /// A vista viva do painel focado da aba `key`.
    pub(super) fn tab_view(&self, key: &TabKey) -> Option<TabView> {
        let block = self.ws.tab(key).and_then(|t| t.block.as_ref());
        self.views
            .get(&PaneKey::new(key, block))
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
        s.tabs
            .iter()
            .map(|t| TabKey {
                host: host.to_owned(),
                session: session.clone(),
                window: t.window.clone(),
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
        self.sync_ports(cx);
        self.sync_agent_titles(cx);
        self.sync_agent_resume(cx);
        let gone: Vec<PaneKey> = self
            .views
            .iter()
            .map(|(k, _)| k)
            .filter(|k| !pane_here(&self.ws, k))
            .cloned()
            .collect();
        self.notice_exits(&gone, cx);
        let (ws, active) = (&self.ws, self.active.as_ref());
        // Host recolhido segue conectado, mas sem streams de terminal: só
        // a aba na tela fica viva.
        // Painel que saiu da aba (fechado, movido) solta a vista.
        self.views.retain(|k, _| {
            pane_here(ws, k)
                && (active == Some(&k.tab) || !ws.host(&k.tab.host).is_some_and(|h| h.collapsed))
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
            None => host.sessions.iter().find(|s| !s.tabs.is_empty())?,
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

/// O painel `k` ainda está no modelo (na aba dele)?
fn pane_here(ws: &Workspace, k: &PaneKey) -> bool {
    ws.tab(&k.tab)
        .is_some_and(|tab| k.block.as_ref().is_none_or(|b| tab.pane(b).is_some()))
}
