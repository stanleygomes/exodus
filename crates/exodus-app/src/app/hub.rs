//! Conexão da casca com cada host: um control por máquina, assinando tudo
//! (`session.attach_all` com `event_scope: all`). Os eventos atualizam o
//! modelo ([`Workspace`]) e vão também para as vistas de terminal da
//! sessão (que usam este mesmo control). Os pedidos que o modelo devolve
//! ([`Effect`]) rodam aqui e as respostas voltam ao modelo.
//!
//! O host local vai pelo socket unix; os remotos (lista do Rex principal,
//! `app/fleet.rs`) pelo primeiro endereço HTTPS que responder.

use std::time::Duration;

use exodus_proto::{Control, ControlEvent, Endpoint, Event, EventMsg, EventScope, SessionId};
use gpui::{AsyncApp, Context, Task, WeakEntity};

use super::{LOCAL_HOST, Root};
use crate::connection;
use crate::fleet::Remote;
use crate::workspace::net::{self, Outcome};
use crate::workspace::requests::{Kind, Next, Requests, Ticket};
use crate::workspace::{Effect, HostStatus, TabKey};

/// Como chegar na máquina.
pub(super) enum Dial {
    /// Endereço fixo (o socket local).
    Fixed(Endpoint),
    /// Host da lista: tenta os endereços, o que funcionou vai primeiro.
    Remote {
        remote: Remote,
        last_good: Option<String>,
    },
}

/// Uma máquina e sua conexão.
pub(super) struct HostConn {
    pub id: String,
    pub dial: Dial,
    pub control: Option<Control>,
    pub(super) connect: Option<Task<()>>,
    pub(super) events: Option<Task<()>>,
    /// Túnel SSH do host por SSH (solto junto com a conexão).
    pub(super) tunnel: Option<crate::fleet::ssh::Tunnel>,
    /// `session.attach`/`session.view` em andamento e na espera.
    requests: Requests,
}

impl HostConn {
    pub fn new(id: &str, endpoint: Endpoint) -> Self {
        Self::with_dial(id, Dial::Fixed(endpoint))
    }

    pub fn remote(remote: Remote) -> Self {
        let id = remote.id.clone();
        Self::with_dial(
            &id,
            Dial::Remote {
                remote,
                last_good: None,
            },
        )
    }

    fn with_dial(id: &str, dial: Dial) -> Self {
        Self {
            id: id.to_owned(),
            dial,
            control: None,
            connect: None,
            events: None,
            tunnel: None,
            requests: Requests::default(),
        }
    }

    /// O host remoto da lista, se for um.
    pub fn as_remote(&self) -> Option<&Remote> {
        match &self.dial {
            Dial::Remote { remote, .. } => Some(remote),
            Dial::Fixed(_) => None,
        }
    }

    /// Endereço para a tela Hosts.
    pub fn address(&self) -> String {
        match &self.dial {
            Dial::Fixed(Endpoint::Unix(p)) => format!("unix://{}", p.display()),
            Dial::Fixed(Endpoint::Https(u) | Endpoint::HttpsWithCa { url: u, .. }) => u.clone(),
            Dial::Remote {
                last_good: Some(url),
                ..
            } => url.clone(),
            Dial::Remote { remote, .. } => remote.endpoints.join(", "),
        }
    }

    /// Esquece a conexão (tarefas e control); as vistas ficam esperando.
    pub fn drop_link(&mut self) {
        self.control = None;
        self.connect = None;
        self.events = None;
        self.tunnel = None;
        self.requests.reset();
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
    pub(super) fn terminals(
        &self,
        host: &str,
    ) -> Vec<(TabKey, gpui::Entity<crate::terminal_view::TerminalView>)> {
        self.views
            .iter()
            .filter(|(k, _)| k.tab.host == host)
            .filter_map(|(k, v)| Some((k.tab.clone(), v.terminal()?.clone())))
            .collect()
    }

    pub(super) fn control(&self, host: &str) -> Option<Control> {
        self.hosts.iter().find(|h| h.id == host)?.control.clone()
    }

    /// Conecta (ou reconecta com o token) o host, tentando até conseguir.
    pub(super) fn connect_host(&mut self, id: &str, token: Option<String>, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        let endpoint = match &self.hosts[i].dial {
            Dial::Fixed(e) => e.clone(),
            Dial::Remote { .. } => return self.dial_remote(id, token, cx),
        };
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
                        let why = crate::fleet::link::human_error(&e);
                        let alive = this.update(cx, |r, cx| {
                            r.set_host_status(&id, HostStatus::Offline(why), cx);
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

    pub(super) fn host_connected(&mut self, id: &str, control: Control, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        tracing::info!(host = %id, "host conectado");
        self.hosts[i].control = Some(control.clone());
        self.hosts[i].requests.reset();
        // A lista de sessões vem de novo (o Moses espera por ela).
        self.moses.loaded.remove(id);
        self.set_host_status(id, HostStatus::Online, cx);
        if id == LOCAL_HOST {
            self.refresh_hosts(cx);
        }
        let rx = control.events();
        let host = id.to_owned();
        self.hosts[i].events = Some(cx.spawn(async move |this, cx| {
            event_loop(this, host, rx, cx).await;
        }));
        self.resync_host(id, cx);
        self.ports_host_connected(id, cx);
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
        if host == LOCAL_HOST {
            self.maybe_hosts_changed(&msg.event, cx);
        }
        self.ports_event(host, &msg.event, cx);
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
        self.set_host_status(
            id,
            HostStatus::Offline(t!("status.reconnecting").into()),
            cx,
        );
        for (_, view) in self.terminals(id) {
            view.update(cx, |v, cx| v.hub_lost(cx));
        }
        self.ports_host_lost(id);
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

    /// Roda um pedido do modelo. `session.attach`/`session.view` passam
    /// pela fila do host ([`Requests`]): um por sessão de cada vez.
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
        let ticket = match &effect {
            Effect::Attach { session, .. } => self.hosts[i].requests.start(session, Kind::Attach),
            Effect::FetchView { session, .. } => self.hosts[i].requests.start(session, Kind::View),
            _ => None,
        };
        if ticket.is_none() && matches!(effect, Effect::Attach { .. } | Effect::FetchView { .. }) {
            return; // espera o pedido em andamento
        }
        let fut = net::request(&control, effect);
        cx.spawn(async move |this, cx| {
            let outcome = fut.await;
            let _ = this.update(cx, |r, cx| r.outcome_arrived(&host, ticket, outcome, cx));
        })
        .detach();
    }

    fn outcome_arrived(
        &mut self,
        host: &str,
        ticket: Option<Ticket>,
        outcome: Outcome,
        cx: &mut Context<Self>,
    ) {
        let next = match (&ticket, self.host_index(host), &outcome) {
            (Some(t), Some(i), Outcome::View { view, .. }) => {
                self.hosts[i].requests.finish(t, view.is_ok())
            }
            _ => Next::Apply,
        };
        if next == Next::Stale {
            return;
        }
        let fx = self.ws.apply_outcome(outcome);
        self.run_effects(fx, cx);
        if let Some(t) = ticket {
            self.after_view(host, t.session, next, cx);
        }
        self.model_changed(cx);
    }

    /// Depois de uma view: manda o pedido que esperava, ou refaz o
    /// `Attach` que falhou (se a sessão ainda existe).
    fn after_view(&mut self, host: &str, session: SessionId, next: Next, cx: &mut Context<Self>) {
        let host = host.to_owned();
        match next {
            Next::ApplyThen(Kind::Attach) => self.run_effect(Effect::Attach { host, session }, cx),
            Next::ApplyThen(Kind::View) => self.run_effect(Effect::FetchView { host, session }, cx),
            Next::RetryAttach(n) => {
                tracing::warn!(host, attempt = n, "attach falhou: tentando de novo");
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(backoff(n)).await;
                    let _ = this.update(cx, |r, cx| {
                        if r.ws.session(&host, &session).is_some() {
                            r.run_effect(Effect::Attach { host, session }, cx);
                        }
                    });
                })
                .detach();
            }
            Next::Apply | Next::Stale => {}
        }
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
