//! A casca dos agentes (DESIGN.md § Agentes): depois de cada mudança do
//! modelo, manda as notificações e o contador da dock ([`Notifier`],
//! criado na primeira vez que precisa), retira a notificação de quem saiu
//! de `blocked` e grava o histórico ([`HistoryWriter`], aberto na primeira
//! transição). Também mantém o foco/janela ativa no rastreador, o relógio
//! da lateral (só com aba visível trabalhando ou esperando) e o
//! Ctrl+Shift+J.

use std::time::Duration;

use exodus_core::agents::{
    Clock, HistoryEvent, HistoryStore, HistoryWriter, SystemClock, default_history_path,
};
use gpui::{Context, Subscription, Task, Window};

use super::Root;
use crate::notify::{Cmd, Notifier};
use crate::workspace::agents::{core_key, model_key};
use crate::workspace::order::{display_name, session_order, tab_order};
use crate::workspace::{AgentOutput, AgentState, TabKey};

/// Passo da animação do `•••` (e do relógio de quem trabalha).
pub(super) const DOTS_STEP_MS: i64 = 400;
/// Relógio de quem só espera ("há N min").
const WAITING_TICK: Duration = Duration::from_secs(15);

/// Estado da casca dos agentes.
#[derive(Default)]
pub(super) struct AgentShell {
    window_active: bool,
    /// Último (aba, janela ativa) passado ao rastreador.
    synced: Option<(Option<TabKey>, bool)>,
    notifier: Option<Notifier>,
    opened: Option<Task<()>>,
    history: Option<HistoryWriter>,
    history_off: bool,
    tick: Option<(Duration, Task<()>)>,
    /// Trazer a janela para frente no próximo desenho ("Abrir").
    raise: bool,
    activation: Option<Subscription>,
}

impl Root {
    /// Observa a janela ativa (chamado ao abrir a janela).
    pub(super) fn watch_activation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.agent.window_active = window.is_window_active();
        let sub = cx.observe_window_activation(window, |this, window, cx| {
            this.agent.window_active = window.is_window_active();
            cx.notify();
        });
        self.agent.activation = Some(sub);
    }

    /// No desenho: foco no rastreador, "Abrir" pendente e o relógio.
    pub(super) fn agents_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = (self.active.clone(), self.agent.window_active);
        if self.agent.synced.as_ref() != Some(&now) {
            self.ws.set_focus(now.0.as_ref(), now.1);
            self.agent.synced = Some(now);
            self.agents_changed(cx);
        }
        if std::mem::take(&mut self.agent.raise) {
            window.activate_window();
        }
        let need = self.tick_need();
        self.set_tick(need, cx);
    }

    /// Depois de mudar o modelo: notificações, contador e histórico.
    pub(super) fn agents_changed(&mut self, cx: &mut Context<Self>) {
        let out = self.ws.take_agent_output();
        let waiting = self.ws.waiting(&self.prefs).len();
        if out.is_empty() && self.agent.notifier.is_none() && waiting == 0 {
            return;
        }
        self.record(&out.history);
        let AgentOutput {
            notifications,
            withdrawn,
            ..
        } = out;
        let notifier = self.notifier(cx);
        for key in withdrawn {
            notifier.send(Cmd::Withdraw(core_key(&key)));
        }
        for n in notifications {
            let place = self.place(&model_key(&n.key));
            self.notifier(cx).send(Cmd::Show(n, place));
        }
        self.notifier(cx).send(Cmd::Count(waiting));
    }

    /// "aba · sessão" para a notificação.
    fn place(&self, key: &TabKey) -> String {
        let tab = self.ws.tab(key).map(|t| display_name(t).to_owned());
        let session = self
            .ws
            .session(&key.host, &key.session)
            .map(|s| s.label.clone());
        [tab, session]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    fn notifier(&mut self, cx: &mut Context<Self>) -> Notifier {
        if let Some(n) = &self.agent.notifier {
            return n.clone();
        }
        let (notifier, opened) = Notifier::dbus();
        self.agent.opened = Some(cx.spawn(async move |this, cx| {
            while let Ok(key) = opened.recv().await {
                let alive = this.update(cx, |r, cx| {
                    r.want = Some(model_key(&key));
                    r.agent.raise = true;
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
        }));
        self.agent.notifier = Some(notifier.clone());
        notifier
    }

    /// Grava no histórico; abre o banco na primeira vez (fecha execuções
    /// que ficaram abertas por um fim abrupto).
    fn record(&mut self, events: &[HistoryEvent]) {
        if events.is_empty() || self.agent.history_off {
            return;
        }
        if self.agent.history.is_none() {
            self.agent.history = open_history();
            self.agent.history_off = self.agent.history.is_none();
        }
        if let Some(w) = &self.agent.history
            && let Err(e) = w.send(events.iter().cloned())
        {
            tracing::warn!(error = %e, "histórico parou");
            self.agent.history = None;
            self.agent.history_off = true;
        }
    }

    /// Ctrl+Shift+J: a próxima aba em `blocked` depois da atual.
    pub(super) fn next_waiting(&mut self) {
        if let Some(key) = self.ws.next_waiting(&self.prefs, self.active.as_ref()) {
            self.want = Some(key);
        }
    }

    /// Precisa de relógio? Só com aba visível na lateral trabalhando
    /// (animação) ou esperando ("há N min").
    fn tick_need(&self) -> Option<Duration> {
        if !self.sidebar {
            return None;
        }
        let mut need = None;
        for h in self.ws.hosts.iter().filter(|h| !h.collapsed) {
            for si in session_order(h, &self.prefs) {
                let s = &h.sessions[si];
                if s.collapsed {
                    continue;
                }
                for ti in tab_order(s, self.prefs.tabs) {
                    match s.tabs[ti].agent {
                        Some(AgentState::Working) => {
                            return Some(Duration::from_millis(DOTS_STEP_MS.unsigned_abs()));
                        }
                        Some(AgentState::Blocked) => need = Some(WAITING_TICK),
                        _ => {}
                    }
                }
            }
        }
        need
    }

    fn set_tick(&mut self, need: Option<Duration>, cx: &mut Context<Self>) {
        if self.agent.tick.as_ref().map(|(d, _)| *d) == need {
            return;
        }
        self.agent.tick = need.map(|every| {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(every).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            });
            (every, task)
        });
    }
}

fn open_history() -> Option<HistoryWriter> {
    let path = default_history_path()?;
    let opened = HistoryStore::open(&path).and_then(|store| {
        let closed = store.close_stale(SystemClock.now_ms())?;
        if closed > 0 {
            tracing::info!(closed, "histórico: execuções abertas fechadas");
        }
        HistoryWriter::spawn(store)
    });
    match opened {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::warn!(error = %e, "histórico desligado");
            None
        }
    }
}
