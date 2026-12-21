//! A casca dos agentes (DESIGN.md § Agentes): depois de cada mudança do
//! modelo, manda as notificações e o contador da dock ([`Notifier`],
//! criado na primeira vez que precisa), retira a notificação de quem saiu
//! de `blocked` e grava o histórico ([`HistoryWriter`], aberto na primeira
//! transição). Também mantém o foco/janela ativa no rastreador, o relógio
//! da lateral (só com aba visível trabalhando ou esperando) e o
//! Ctrl+Shift+J.

use std::time::Duration;

use exodus_core::agents::{Clock, HistoryEvent, HistoryWriter, SystemClock, default_history_path};
use gpui::{Context, Task, Window};

use super::Root;
use crate::notify::{self, Notifier};
use crate::workspace::agents::model_key;
use crate::workspace::order::{display_name, session_order, tab_order};
use crate::workspace::{AgentState, TabKey};

/// Passo da animação do `•••` (e do relógio de quem trabalha).
pub(super) const DOTS_STEP_MS: i64 = 400;
/// Relógio de quem só espera ("há N min").
const WAITING_TICK: Duration = Duration::from_secs(15);

/// Estado da casca dos agentes.
#[derive(Default)]
pub(super) struct AgentShell {
    /// Último (aba, janela ativa) passado ao rastreador.
    synced: Option<(Option<TabKey>, bool)>,
    notifier: Option<Notifier>,
    opened: Option<Task<()>>,
    history: Option<HistoryWriter>,
    history_off: bool,
    tick: Option<(Duration, Task<()>)>,
    /// Trazer a janela para frente no próximo desenho ("Abrir").
    raise: bool,
    /// O último estado mandado nos eventos da API.
    pub(super) api_seen: super::api_state::Seen,
}

impl Root {
    /// No desenho: foco no rastreador, "Abrir" pendente e o relógio.
    pub(super) fn agents_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = (self.active.clone(), self.window_active);
        if self.agent.synced.as_ref() != Some(&now) {
            self.ws.set_focus(now.0.as_ref(), now.1);
            self.agent.synced = Some(now);
            self.agents_changed(cx);
            // O foco mudou o modelo durante o desenho: a lateral em cache
            // (`pane`) precisa se refazer no próximo quadro.
            cx.notify();
        }
        if std::mem::take(&mut self.agent.raise) {
            window.activate_window();
        }
        let need = if self.any_tab_loading(cx) {
            Some(Duration::from_millis(DOTS_STEP_MS.unsigned_abs()))
        } else {
            self.tick_need()
        };
        self.set_tick(need, cx);
    }

    /// Depois de mudar o modelo: notificações, contador e histórico.
    pub(super) fn agents_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_power(cx);
        self.api_events();
        let out = self.ws.take_agent_output();
        let waiting = self.ws.waiting(&self.prefs).len();
        if out.is_empty() && self.agent.notifier.is_none() && waiting == 0 {
            return;
        }
        let cfg = &self.config.notifications;
        let place = |k: &exodus_core::agents::TabKey| self.place(&model_key(k));
        let (history, cmds) = notify::commands(out, waiting, cfg, self.window_active, place);
        self.record(history);
        let notifier = self.notifier(cx);
        for cmd in cmds {
            notifier.send(cmd);
        }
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

    pub(super) fn notifier(&mut self, cx: &mut Context<Self>) -> Notifier {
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

    /// Grava no histórico; abre o banco na primeira vez, na thread do
    /// escritor (fecha lá as execuções que ficaram abertas e continua as
    /// que o `Initial` confirmar ativas).
    fn record(&mut self, events: Vec<HistoryEvent>) {
        if events.is_empty() || self.agent.history_off {
            return;
        }
        if self.agent.history.is_none() {
            self.agent.history = open_history();
            self.agent.history_off = self.agent.history.is_none();
        }
        if let Some(w) = &self.agent.history
            && let Err(e) = w.send(events)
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
                        Some(AgentState::Blocked) => need = sooner(need, WAITING_TICK),
                        // O ✓ quica a cada tanto (rows::badge).
                        Some(AgentState::Done) => {
                            need = sooner(need, crate::motion::BOUNCE_EVERY);
                        }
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

/// O relógio mais curto entre o que já se pedia e `every`.
fn sooner(need: Option<Duration>, every: Duration) -> Option<Duration> {
    Some(need.map_or(every, |n| n.min(every)))
}

fn open_history() -> Option<HistoryWriter> {
    let path = default_history_path()?;
    match HistoryWriter::open(path, SystemClock.now_ms()) {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::warn!(error = %e, "histórico desligado");
            None
        }
    }
}
