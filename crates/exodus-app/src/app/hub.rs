//! Conexão da casca com cada host: um control por máquina, assinando tudo
//! (`session.attach_all` com `event_scope: all`). Os eventos atualizam o
//! modelo ([`Workspace`]) e vão também para as vistas de terminal da
//! sessão (que usam este mesmo control). Os pedidos que o modelo devolve
//! ([`Effect`]) rodam aqui e as respostas voltam ao modelo.
//!
//! Por enquanto só o host local (socket unix); o modelo aceita vários e o
//! remoto entra no M8.

use std::collections::HashSet;
use std::time::Duration;

use exodus_proto::{Control, ControlEvent, Endpoint, Event, EventMsg, EventScope, SessionId};
use gpui::{AsyncApp, Context, Task, WeakEntity};

use super::Root;
use crate::connection;
use crate::workspace::net::{self, Outcome};
use crate::workspace::{Effect, HostStatus, TabKey};

/// Uma máquina e sua conexão.
pub(super) struct HostConn {
    pub id: String,
    pub endpoint: Endpoint,
    pub control: Option<Control>,
    connect: Option<Task<()>>,
    events: Option<Task<()>>,
    /// `session.view` em andamento, e sessões que mudaram durante.
    inflight: HashSet<SessionId>,
    dirty: HashSet<SessionId>,
}

impl HostConn {
    pub fn new(id: &str, endpoint: Endpoint) -> Self {
        Self {
            id: id.to_owned(),
            endpoint,
            control: None,
            connect: None,
            events: None,
            inflight: HashSet::new(),
            dirty: HashSet::new(),
        }
    }
}

/// Espera antes da tentativa `attempt` (0, 1, ...): 250 ms dobrando até 5 s.
fn backoff(attempt: u32) -> Duration {
    Duration::from_millis(250u64.saturating_mul(1 << attempt.min(5)).min(5_000))
}

impl Root {
    pub(super) fn host_index(&self, id: &str) -> Option<usize> {
        self.hosts.iter().position(|h| h.id == id)
    }

    /// As vistas de terminal vivas do host.
    fn terminals(
        &self,
        host: &str,
    ) -> Vec<(TabKey, gpui::Entity<crate::terminal_view::TerminalView>)> {
        self.views
            .iter()
            .filter(|(k, _)| k.host == host)
            .filter_map(|(k, v)| Some((k.clone(), v.terminal()?.clone())))
            .collect()
    }

    pub(super) fn control(&self, host: &str) -> Option<Control> {
        self.hosts.iter().find(|h| h.id == host)?.control.clone()
    }

    /// Conecta (ou reconecta com o token) o host, tentando até conseguir.
    pub(super) fn connect_host(&mut self, id: &str, token: Option<String>, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        let endpoint = self.hosts[i].endpoint.clone();
        let id = id.to_owned();
        self.hosts[i].connect = Some(cx.spawn(async move |this, cx| {
            let mut attempt = 0;
            loop {
                match connection::connect(endpoint.clone(), token.clone()).await {
                    Ok(control) => {
                        let _ = this.update(cx, |r, cx| r.host_connected(&id, control, cx));
                        return;
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, attempt, host = %id, "host sem conexão");
                        let why = format!("{e:#}");
                        let alive = this.update(cx, |r, cx| {
                            r.ws.set_status(&id, HostStatus::Offline(why));
                            cx.notify();
                        });
                        if alive.is_err() {
                            return;
                        }
                    }
                }
                cx.background_executor().timer(backoff(attempt)).await;
                attempt += 1;
            }
        }));
    }

    fn host_connected(&mut self, id: &str, control: Control, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        tracing::info!(host = %id, "host conectado");
        self.hosts[i].control = Some(control.clone());
        self.hosts[i].inflight.clear();
        self.hosts[i].dirty.clear();
        self.ws.set_status(id, HostStatus::Online);
        let rx = control.events();
        let host = id.to_owned();
        self.hosts[i].events = Some(cx.spawn(async move |this, cx| {
            event_loop(this, host, rx, cx).await;
        }));
        self.resync_host(id, cx);
        for (_, view) in self.terminals(id) {
            let control = control.clone();
            view.update(cx, |v, cx| v.hub_restored(control, cx));
        }
        cx.notify();
    }

    /// Relê tudo do host: lista de sessões e a view de cada uma.
    pub(super) fn resync_host(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(control) = self.control(id) else {
            return;
        };
        let fut = control.attach_all(EventScope::All);
        let host = id.to_owned();
        cx.spawn(async move |this, cx| match fut.await {
            Ok(list) => {
                let _ = this.update(cx, |r, cx| {
                    let fx = r.ws.set_sessions(&host, &list);
                    r.run_effects(fx, cx);
                    r.sessions_loaded(&host, list.is_empty(), cx);
                });
            }
            Err(e) => tracing::warn!(error = %e, "attach_all falhou"),
        })
        .detach();
    }

    /// Um evento do control do host; `false` = parar de escutar.
    fn on_hub_event(&mut self, host: &str, event: ControlEvent, cx: &mut Context<Self>) -> bool {
        match event {
            ControlEvent::Event(msg) => {
                self.on_server_event(host, msg, cx);
                true
            }
            ControlEvent::Gap(_) | ControlEvent::Overflow { .. } => {
                self.events_lost(host, &event, cx);
                true
            }
            ControlEvent::Closed(reason) => {
                self.host_lost(host, reason, cx);
                false
            }
        }
    }

    fn on_server_event(&mut self, host: &str, msg: EventMsg, cx: &mut Context<Self>) {
        if let Event::Session { session_id, .. } = &msg.event {
            let event = ControlEvent::Event(msg.clone());
            self.forward(host, Some(session_id), &event, cx);
        }
        let fx = self.ws.apply_event(host, &msg.event);
        self.run_effects(fx, cx);
        self.model_changed(cx);
    }

    fn events_lost(&mut self, host: &str, event: &ControlEvent, cx: &mut Context<Self>) {
        tracing::warn!(host, "eventos perdidos: relendo o host");
        self.forward(host, None, event, cx);
        self.resync_host(host, cx);
    }

    fn host_lost(&mut self, id: &str, reason: Option<(u16, String)>, cx: &mut Context<Self>) {
        tracing::warn!(?reason, host = id, "control do host caiu");
        let Some(i) = self.host_index(id) else { return };
        let token = self.hosts[i]
            .control
            .take()
            .and_then(|c| c.reconnect_token().map(str::to_owned));
        self.ws
            .set_status(id, HostStatus::Offline("reconectando…".into()));
        for (_, view) in self.terminals(id) {
            view.update(cx, |v, cx| v.hub_lost(cx));
        }
        self.connect_host(id, token, cx);
        cx.notify();
    }

    /// Repassa o evento às vistas do host (da sessão, se dada).
    fn forward(
        &self,
        host: &str,
        session: Option<&SessionId>,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        for (key, view) in self.terminals(host) {
            if session.is_none_or(|s| *s == key.session) {
                let event = event.clone();
                view.update(cx, |v, cx| v.hub_event(event, cx));
            }
        }
    }

    pub(super) fn run_effects(&mut self, effects: Vec<Effect>, cx: &mut Context<Self>) {
        for effect in effects {
            self.run_effect(effect, cx);
        }
    }

    /// Roda um pedido do modelo. `session.view` vai um por sessão de cada
    /// vez: uma mudança no meio pede outro no fim.
    fn run_effect(&mut self, effect: Effect, cx: &mut Context<Self>) {
        let host = match &effect {
            Effect::Attach { host, .. }
            | Effect::FetchView { host, .. }
            | Effect::FetchInfo { host, .. }
            | Effect::ListDir { host, .. } => host.clone(),
        };
        let control = self
            .host_index(&host)
            .and_then(|i| self.hosts[i].control.clone());
        let (Some(i), Some(control)) = (self.host_index(&host), control) else {
            if let Effect::ListDir { path, .. } = &effect {
                self.ws.list_dropped(&host, path);
            }
            return;
        };
        if let Effect::Attach { session, .. } | Effect::FetchView { session, .. } = &effect
            && !self.hosts[i].inflight.insert(session.clone())
        {
            self.hosts[i].dirty.insert(session.clone());
            return;
        }
        let fut = net::request(&control, effect);
        cx.spawn(async move |this, cx| {
            let outcome = fut.await;
            let _ = this.update(cx, |r, cx| r.outcome_arrived(&host, outcome, cx));
        })
        .detach();
    }

    fn outcome_arrived(&mut self, host: &str, outcome: Outcome, cx: &mut Context<Self>) {
        let session = match &outcome {
            Outcome::View { session, .. } => Some(session.clone()),
            _ => None,
        };
        let fx = self.ws.apply_outcome(outcome);
        self.run_effects(fx, cx);
        if let (Some(session), Some(i)) = (session, self.host_index(host)) {
            self.hosts[i].inflight.remove(&session);
            if self.hosts[i].dirty.remove(&session) {
                let host = host.to_owned();
                self.run_effect(Effect::FetchView { host, session }, cx);
            }
        }
        self.model_changed(cx);
    }

    /// A aba existe no modelo e tem bloco?
    pub(super) fn tab_ready(&self, key: &TabKey) -> bool {
        self.ws.tab(key).is_some_and(|t| t.block.is_some())
    }
}

async fn event_loop(
    this: WeakEntity<Root>,
    host: String,
    rx: async_channel::Receiver<ControlEvent>,
    cx: &mut AsyncApp,
) {
    loop {
        let event = rx.recv().await.unwrap_or(ControlEvent::Closed(None));
        let keep = this.update(cx, |r, cx| r.on_hub_event(&host, event, cx));
        if !matches!(keep, Ok(true)) {
            return;
        }
    }
}
