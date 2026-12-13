//! Agentes na lateral: os eventos do bloco (OSC 7501, bell, OSC 9/777) vão
//! ao `exodus_core::agents::AgentTracker`, que decide estado, atenção,
//! notificação e histórico. O modelo copia o resultado para a aba e junta
//! o que a casca precisa fazer fora ([`AgentOutput`]: notificar, retirar a
//! notificação de `blocked`, gravar no histórico).

use std::collections::HashSet;

use exodus_core::agents::{
    self, AgentTracker, Attention, BlockKind, Clock, HistoryEvent, ManualClock, Notification,
    Phase, StatusReport, SystemClock,
};
use exodus_proto::event::block::ProgramStatusRecord;
use exodus_proto::{SessionId, WindowId};

use super::apply::find_tab_mut;
use super::order::{SortPrefs, session_order, tab_order};
use super::{AgentState, Tab, TabKey};

/// Relógio do rastreador: o do sistema, ou um manual nos testes.
#[derive(Debug, Clone)]
pub enum AgentClock {
    /// Relógio real.
    System,
    /// Só anda quando mandam (testes).
    Manual(ManualClock),
}

impl Clock for AgentClock {
    fn now_ms(&self) -> i64 {
        match self {
            Self::System => SystemClock.now_ms(),
            Self::Manual(c) => c.now_ms(),
        }
    }
}

/// O que a casca precisa fazer depois de eventos de agentes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AgentOutput {
    /// Notificações nativas a mostrar.
    pub notifications: Vec<Notification>,
    /// Abas que saíram de `blocked` (ou fecharam): retirar a notificação.
    pub withdrawn: Vec<TabKey>,
    /// Linhas do histórico a gravar.
    pub history: Vec<HistoryEvent>,
}

impl AgentOutput {
    /// Nada a fazer?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.notifications.is_empty() && self.withdrawn.is_empty() && self.history.is_empty()
    }
}

/// O que a linha da aba mostra do agente, além do estado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentInfo {
    /// Motivo de `blocked`.
    pub kind: Option<BlockKind>,
    /// `msg` do último status.
    pub msg: Option<String>,
    /// Quando o estado atual começou (ms): "esperando há 4 min".
    pub since_ms: Option<i64>,
    /// Início da execução em andamento (ms): o tempo decorrido.
    pub started_ms: Option<i64>,
    /// Duração da última execução (done/error).
    pub duration_ms: Option<i64>,
}

/// Estado dos agentes de todas as abas.
#[derive(Debug)]
pub(super) struct Agents {
    tracker: AgentTracker<AgentClock>,
    clock: AgentClock,
    /// Abas que o rastreador conhece (para esquecer as que fecharam).
    known: HashSet<TabKey>,
    /// Abas que já tiveram o estado de abertura (`Initial`): só o primeiro
    /// continua a execução que a sessão anterior do app deixou aberta.
    opened: HashSet<TabKey>,
    out: AgentOutput,
    window_active: bool,
}

impl Default for Agents {
    fn default() -> Self {
        Self::new(AgentClock::System)
    }
}

/// A chave do core (só texto) para uma aba do modelo.
#[must_use]
pub fn core_key(key: &TabKey) -> agents::TabKey {
    agents::TabKey::new(&key.host, key.session.as_str(), key.window.as_str())
}

/// A aba do modelo para uma chave do core.
#[must_use]
pub fn model_key(key: &agents::TabKey) -> TabKey {
    TabKey {
        host: key.host.clone(),
        session: SessionId(key.session.clone()),
        window: WindowId(key.tab.clone()),
    }
}

/// O registro do Rex no formato do core.
#[must_use]
pub fn report(id: &str, record: &ProgramStatusRecord) -> StatusReport {
    StatusReport {
        id: id.to_owned(),
        state: record.state.clone(),
        kind: record.kind.clone(),
        app: record.effective_app.clone().or_else(|| record.app.clone()),
        msg: record.msg.clone(),
    }
}

/// O que um evento de bloco pede ao rastreador.
pub(super) enum Signal<'a> {
    Status(StatusReport),
    Removed(&'a [String]),
    Bell,
    Desktop {
        title: &'a str,
        body: &'a str,
    },
    Cwd(Option<&'a str>),
    /// Estado lido na abertura (`terminal.program_status`): sem notificar
    /// e sem gravar execuções que já tinham terminado.
    Initial(Option<StatusReport>),
}

impl Agents {
    pub(super) fn new(clock: AgentClock) -> Self {
        Self {
            tracker: AgentTracker::new(clock.clone()),
            clock,
            known: HashSet::new(),
            opened: HashSet::new(),
            out: AgentOutput::default(),
            window_active: true,
        }
    }

    pub(super) fn window_active(&self) -> bool {
        self.window_active
    }

    pub(super) fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    /// Passa um evento da aba `key` ao rastreador e atualiza `tab`.
    pub(super) fn feed(&mut self, key: &TabKey, tab: &mut Tab, signal: Signal<'_>) {
        let ck = core_key(key);
        self.known.insert(key.clone());
        let was_blocked = self.phase(&ck) == Phase::Blocked;
        match signal {
            Signal::Status(r) => {
                let up = self.tracker.on_status_changed(&ck, &r);
                self.take(up);
            }
            Signal::Removed(ids) => {
                let up = self.tracker.on_status_removed(&ck, ids);
                self.take(up);
            }
            Signal::Bell => {
                let n = self.tracker.on_bell(&ck);
                self.out.notifications.extend(n);
            }
            Signal::Desktop { title, body } => {
                let n = self.tracker.on_desktop_notification(&ck, title, body);
                self.out.notifications.extend(n);
            }
            Signal::Cwd(cwd) => self.tracker.set_cwd(&ck, cwd),
            Signal::Initial(r) => {
                let first = self.opened.insert(key.clone());
                self.initial(&ck, r.as_ref(), first);
            }
        }
        if was_blocked && self.phase(&ck) != Phase::Blocked {
            self.out.withdrawn.push(key.clone());
        }
        self.sync(&ck, tab);
    }

    fn initial(&mut self, ck: &agents::TabKey, r: Option<&StatusReport>, first: bool) {
        let mut up = match r {
            Some(r) => self.tracker.on_status_changed(ck, r),
            None => self.tracker.on_status_removed(ck, &[String::new()]),
        };
        up.notification = None;
        // `done`/`error` avulso achado na abertura é notícia velha, não
        // execução. Na primeira leitura da aba, quem já estava trabalhando
        // continua a execução que o histórico deixou aberta (`Resumed`).
        up.history = up
            .history
            .into_iter()
            .filter_map(|e| match e {
                HistoryEvent::Started(run) if first => Some(HistoryEvent::Resumed(run)),
                HistoryEvent::Finished(run) if run.ended_ms == Some(run.started_ms) => None,
                e => Some(e),
            })
            .collect();
        self.take(up);
    }

    fn take(&mut self, up: agents::Update) {
        self.out.notifications.extend(up.notification);
        self.out.history.extend(up.history);
    }

    fn phase(&self, ck: &agents::TabKey) -> Phase {
        self.tracker.view(ck).map_or(Phase::Idle, |v| v.phase)
    }

    /// Copia o que o rastreador sabe para a aba.
    fn sync(&self, ck: &agents::TabKey, tab: &mut Tab) {
        let Some(v) = self.tracker.view(ck) else {
            return;
        };
        let running = v.phase.is_running();
        tab.agent = match (v.phase, v.attention) {
            (Phase::Working, _) => Some(AgentState::Working),
            (Phase::Blocked, _) => Some(AgentState::Blocked),
            (Phase::Error, _) => Some(AgentState::Error),
            (Phase::Done, Attention::DoneUnseen) => Some(AgentState::Done),
            _ => None,
        };
        tab.unseen = v.unseen_bell;
        tab.last_activity_ms = v.last_activity_ms;
        let now = self.now_ms();
        tab.agent_info = AgentInfo {
            kind: v.block_kind,
            msg: v.msg,
            since_ms: v.phase_since_ms,
            started_ms: v.elapsed_ms.filter(|_| running).map(|e| now - e),
            duration_ms: v.elapsed_ms.filter(|_| !running),
        };
    }

    /// Foco e janela ativa (o que conta como "visto").
    pub(super) fn set_focus(&mut self, key: Option<&TabKey>, window_active: bool) {
        self.window_active = window_active;
        self.tracker.set_window_active(window_active);
        self.tracker.set_focus(key.map(core_key));
    }

    /// Recopia a aba, se o rastreador a conhece (depois de foco/janela).
    pub(super) fn resync(&self, key: &TabKey, tab: &mut Tab) {
        if self.known.contains(key) {
            self.sync(&core_key(key), tab);
        }
    }

    /// Esquece abas que sumiram do modelo (fecha a execução no histórico).
    pub(super) fn prune(&mut self, exists: impl Fn(&TabKey) -> bool) {
        let gone: Vec<TabKey> = self.known.iter().filter(|k| !exists(k)).cloned().collect();
        for key in gone {
            let ck = core_key(&key);
            if self.phase(&ck) == Phase::Blocked {
                self.out.withdrawn.push(key.clone());
            }
            let up = self.tracker.forget(&ck);
            self.out.history.extend(up.history);
            self.known.remove(&key);
            self.opened.remove(&key);
        }
    }

    pub(super) fn attention_in_session(&self, host: &str, session: &SessionId) -> usize {
        self.tracker.attention_in_session(host, session.as_str())
    }

    pub(super) fn attention_on_host(&self, host: &str) -> usize {
        self.tracker.attention_on_host(host)
    }

    pub(super) fn take_output(&mut self) -> AgentOutput {
        std::mem::take(&mut self.out)
    }
}

impl super::Workspace {
    pub(super) fn set_app(&mut self, key: &TabKey, app: Option<String>) {
        if let Some(tab) = find_tab_mut(&mut self.hosts, key) {
            tab.app = app;
        }
    }

    pub(super) fn feed(&mut self, key: &TabKey, signal: Signal<'_>) {
        let Self { hosts, agents, .. } = self;
        if let Some(tab) = find_tab_mut(hosts, key) {
            agents.feed(key, tab, signal);
        }
    }

    /// Esquece no rastreador as abas que sumiram do modelo.
    pub(super) fn prune_agents(&mut self) {
        let Self { hosts, agents, .. } = self;
        agents.prune(|k| {
            hosts
                .iter()
                .filter(|h| h.id == k.host)
                .flat_map(|h| h.sessions.iter().filter(|s| s.id == k.session))
                .any(|s| s.tabs.iter().any(|t| t.window == k.window))
        });
    }

    /// O que a casca precisa fazer (notificar, retirar, gravar) desde a
    /// última chamada.
    pub fn take_agent_output(&mut self) -> AgentOutput {
        self.agents.take_output()
    }

    /// Modelo vazio com outro relógio para os agentes (testes).
    #[must_use]
    pub fn with_agent_clock(clock: ManualClock) -> Self {
        Self {
            agents: Agents::new(AgentClock::Manual(clock)),
            ..Self::default()
        }
    }

    /// Agora, no relógio dos agentes (ms).
    #[must_use]
    pub fn agent_now_ms(&self) -> i64 {
        self.agents.now_ms()
    }

    /// Abas da sessão que pedem atenção (blocked, erro, terminou e não vista).
    #[must_use]
    pub fn attention_in_session(&self, host: &str, session: &SessionId) -> usize {
        self.agents.attention_in_session(host, session)
    }

    /// Abas do host que pedem atenção.
    #[must_use]
    pub fn attention_on_host(&self, host: &str) -> usize {
        self.agents.attention_on_host(host)
    }

    /// Abas em `blocked`, na ordem da tela: o "N precisam de você".
    #[must_use]
    pub fn waiting(&self, prefs: &SortPrefs) -> Vec<TabKey> {
        let blocked = |k: &TabKey| {
            self.tab(k)
                .is_some_and(|t| t.agent == Some(AgentState::Blocked))
        };
        screen_order(self, prefs)
            .into_iter()
            .filter(blocked)
            .collect()
    }

    /// A próxima aba em `blocked` depois de `current` (em volta, em
    /// qualquer sessão/host): Ctrl+Shift+J.
    #[must_use]
    pub fn next_waiting(&self, prefs: &SortPrefs, current: Option<&TabKey>) -> Option<TabKey> {
        let all = screen_order(self, prefs);
        let start = current
            .and_then(|c| all.iter().position(|k| k == c))
            .map_or(0, |p| p + 1);
        let blocked = |k: &&TabKey| {
            self.tab(k)
                .is_some_and(|t| t.agent == Some(AgentState::Blocked))
        };
        all[start..]
            .iter()
            .chain(&all[..start])
            .find(blocked)
            .cloned()
    }
}

/// Todas as abas na ordem da lateral (hosts, sessões e abas ordenadas).
fn screen_order(ws: &super::Workspace, prefs: &SortPrefs) -> Vec<TabKey> {
    let mut out = Vec::new();
    for h in &ws.hosts {
        for si in session_order(h, prefs) {
            let s = &h.sessions[si];
            out.extend(tab_order(s, prefs.tabs).into_iter().map(|ti| TabKey {
                host: h.id.clone(),
                session: s.id.clone(),
                window: s.tabs[ti].window.clone(),
            }));
        }
    }
    out
}
