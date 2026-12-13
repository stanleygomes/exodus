//! The per-tab agent state machine.

use std::collections::HashMap;

use super::clock::Clock;
use super::types::{
    Attention, BlockKind, HistoryEvent, Notification, NotifyKind, Phase, Run, StatusReport, TabKey,
    Update,
};

/// Minimum gap between two bell (or identical desktop) notifications.
const REPEAT_GAP_MS: i64 = 5_000;

#[derive(Debug, Default)]
struct TabState {
    phase: Phase,
    kind: Option<BlockKind>,
    app: Option<String>,
    msg: Option<String>,
    cwd: Option<String>,
    /// Run in progress (working or blocked).
    run: Option<Run>,
    /// Duration of the last finished run.
    last_duration_ms: Option<i64>,
    unseen_done: bool,
    unseen_bell: bool,
    last_activity_ms: Option<i64>,
    phase_since_ms: Option<i64>,
    last_notified: Option<NotifyKind>,
    last_bell_ms: Option<i64>,
    last_desktop: Option<(String, String, i64)>,
}

/// What the UI needs to draw one tab row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabView {
    /// Current state.
    pub phase: Phase,
    /// Why it is blocked, when it is.
    pub block_kind: Option<BlockKind>,
    /// Agent or program name.
    pub app: Option<String>,
    /// Last status message (tooltip).
    pub msg: Option<String>,
    /// Time since the run started (working/blocked) or how long the last
    /// run took (done/error); `None` otherwise.
    pub elapsed_ms: Option<i64>,
    /// What the tab asks of the user.
    pub attention: Attention,
    /// Blue dot: a bell or notification not seen yet.
    pub unseen_bell: bool,
    /// Unix ms of the last state change or notification.
    pub last_activity_ms: Option<i64>,
    /// Unix ms when the current state began ("waiting for 4 min").
    pub phase_since_ms: Option<i64>,
}

/// State machine for all tabs of all hosts.
#[derive(Debug)]
pub struct AgentTracker<C: Clock> {
    clock: C,
    tabs: HashMap<TabKey, TabState>,
    focus: Option<TabKey>,
    window_active: bool,
}

impl<C: Clock> AgentTracker<C> {
    /// New tracker; the window starts active with no tab focused.
    pub fn new(clock: C) -> Self {
        Self {
            clock,
            tabs: HashMap::new(),
            focus: None,
            window_active: true,
        }
    }

    /// Sets the focused tab. A focused tab in an active window counts as
    /// seen: `done` and the blue dot clear.
    pub fn set_focus(&mut self, key: Option<TabKey>) {
        self.focus = key;
        self.mark_seen();
    }

    /// Tells whether the app window is the active one.
    pub fn set_window_active(&mut self, active: bool) {
        self.window_active = active;
        self.mark_seen();
    }

    fn visible(&self, key: &TabKey) -> bool {
        self.window_active && self.focus.as_ref() == Some(key)
    }

    fn mark_seen(&mut self) {
        let Some(key) = self.focus.clone().filter(|_| self.window_active) else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(&key) {
            tab.unseen_done = false;
            tab.unseen_bell = false;
        }
    }

    /// Folder of the tab (`pwd_changed`), stored with the next run.
    pub fn set_cwd(&mut self, key: &TabKey, cwd: Option<&str>) {
        let tab = self.tabs.entry(key.clone()).or_default();
        tab.cwd = cwd.map(str::to_owned);
    }

    /// `program_status_changed`.
    pub fn on_status_changed(&mut self, key: &TabKey, report: &StatusReport) -> Update {
        if !report.id.is_empty() {
            return Update::default();
        }
        let (now, visible) = (self.clock.now_ms(), self.visible(key));
        let tab = self.tabs.entry(key.clone()).or_default();
        if report.app.is_some() {
            tab.app.clone_from(&report.app);
        }
        tab.msg.clone_from(&report.msg);
        let phase = Phase::parse(&report.state);
        let kind = (phase == Phase::Blocked).then(|| BlockKind::parse(report.kind.as_deref()));
        if phase == tab.phase && kind == tab.kind {
            return Update::default();
        }
        tab.transition(key, phase, kind, now, visible)
    }

    /// `program_status_removed`: only the root record (empty id) matters.
    pub fn on_status_removed(&mut self, key: &TabKey, ids: &[String]) -> Update {
        if !ids.iter().any(String::is_empty) {
            return Update::default();
        }
        let now = self.clock.now_ms();
        let Some(tab) = self.tabs.get_mut(key) else {
            return Update::default();
        };
        // A finished agent keeps its check mark until the tab is seen.
        if tab.phase == Phase::Done {
            return Update::default();
        }
        tab.transition(key, Phase::Idle, None, now, false)
    }

    /// `bell`: blue dot plus a notification (unless the tab is in view).
    pub fn on_bell(&mut self, key: &TabKey) -> Option<Notification> {
        let (now, visible) = (self.clock.now_ms(), self.visible(key));
        if visible {
            return None;
        }
        let tab = self.tabs.entry(key.clone()).or_default();
        tab.unseen_bell = true;
        tab.last_activity_ms = Some(now);
        if tab.last_bell_ms.is_some_and(|t| now - t < REPEAT_GAP_MS) {
            return None;
        }
        tab.last_bell_ms = Some(now);
        let title = tab.app.clone().unwrap_or_else(|| "Terminal".into());
        Some(Notification {
            key: key.clone(),
            kind: NotifyKind::Bell,
            title,
            body: String::new(),
        })
    }

    /// `desktop_notification` (OSC 9 / OSC 777).
    pub fn on_desktop_notification(
        &mut self,
        key: &TabKey,
        title: &str,
        body: &str,
    ) -> Option<Notification> {
        let (now, visible) = (self.clock.now_ms(), self.visible(key));
        if visible {
            return None;
        }
        let tab = self.tabs.entry(key.clone()).or_default();
        tab.unseen_bell = true;
        tab.last_activity_ms = Some(now);
        let same = tab
            .last_desktop
            .as_ref()
            .is_some_and(|(t, b, at)| t == title && b == body && now - at < REPEAT_GAP_MS);
        tab.last_desktop = Some((title.to_owned(), body.to_owned(), now));
        if same {
            return None;
        }
        let shown = if title.is_empty() {
            tab.app.clone().unwrap_or_default()
        } else {
            title.to_owned()
        };
        Some(Notification {
            key: key.clone(),
            kind: NotifyKind::Desktop,
            title: shown,
            body: body.to_owned(),
        })
    }

    /// The tab was closed: ends its run (if any) and forgets it.
    pub fn forget(&mut self, key: &TabKey) -> Update {
        let now = self.clock.now_ms();
        let mut up = Update::default();
        if let Some(mut tab) = self.tabs.remove(key)
            && let Some(run) = tab.finish_run(Phase::Idle, now)
        {
            up.history.push(HistoryEvent::Finished(run));
        }
        if self.focus.as_ref() == Some(key) {
            self.focus = None;
        }
        up
    }

    /// State of a tab for drawing; `None` for unknown tabs.
    pub fn view(&self, key: &TabKey) -> Option<TabView> {
        let now = self.clock.now_ms();
        self.tabs.get(key).map(|t| t.view(now))
    }

    /// Tabs of one session that ask for attention.
    pub fn attention_in_session(&self, host: &str, session: &str) -> usize {
        self.count(|k| k.host == host && k.session == session)
    }

    /// Tabs of one host that ask for attention.
    pub fn attention_on_host(&self, host: &str) -> usize {
        self.count(|k| k.host == host)
    }

    fn count(&self, pick: impl Fn(&TabKey) -> bool) -> usize {
        let attention = |t: &TabState| t.attention() != Attention::None;
        self.tabs
            .iter()
            .filter(|(k, t)| pick(k) && attention(t))
            .count()
    }
}

impl TabState {
    fn attention(&self) -> Attention {
        match self.phase {
            Phase::Blocked => Attention::Blocked,
            Phase::Error => Attention::Error,
            Phase::Done if self.unseen_done => Attention::DoneUnseen,
            _ => Attention::None,
        }
    }

    fn view(&self, now: i64) -> TabView {
        let elapsed_ms = match (&self.run, self.phase) {
            (Some(run), _) => Some((now - run.started_ms).max(0)),
            (None, Phase::Done | Phase::Error) => self.last_duration_ms,
            _ => None,
        };
        TabView {
            phase: self.phase,
            block_kind: self.kind,
            app: self.app.clone(),
            msg: self.msg.clone(),
            elapsed_ms,
            attention: self.attention(),
            unseen_bell: self.unseen_bell,
            last_activity_ms: self.last_activity_ms,
            phase_since_ms: self.phase_since_ms,
        }
    }

    fn make_run(&self, key: &TabKey, phase: Phase, now: i64) -> Run {
        Run {
            key: key.clone(),
            app: self.app.clone(),
            started_ms: now,
            ended_ms: None,
            state: phase,
            msg: self.msg.clone(),
            cwd: self.cwd.clone(),
        }
    }

    /// Ends the run in progress with `phase` as final state.
    fn finish_run(&mut self, phase: Phase, now: i64) -> Option<Run> {
        let mut run = self.run.take()?;
        run.ended_ms = Some(now);
        run.state = phase;
        run.msg.clone_from(&self.msg);
        run.app = self.app.clone().or(run.app);
        self.last_duration_ms = run.duration_ms();
        Some(run)
    }

    fn transition(
        &mut self,
        key: &TabKey,
        phase: Phase,
        kind: Option<BlockKind>,
        now: i64,
        visible: bool,
    ) -> Update {
        let mut up = Update::default();
        self.phase = phase;
        self.kind = kind;
        self.last_activity_ms = Some(now);
        self.phase_since_ms = Some(now);
        self.track_run(key, phase, now, &mut up);
        self.unseen_done = phase == Phase::Done && !visible;
        let reason = match phase {
            Phase::Blocked => Some(NotifyKind::Blocked(kind.unwrap_or(BlockKind::Other))),
            Phase::Done => Some(NotifyKind::Done),
            Phase::Error => Some(NotifyKind::Error),
            Phase::Idle | Phase::Working => None,
        };
        // The same transition is never announced twice.
        if reason != self.last_notified {
            self.last_notified = reason;
            if let (Some(kind), false) = (reason, visible) {
                let title = self.app.clone().unwrap_or_else(|| "Terminal".into());
                let body = self.msg.clone().unwrap_or_default();
                up.notification = Some(Notification {
                    key: key.clone(),
                    kind,
                    title,
                    body,
                });
            }
        }
        up
    }

    fn track_run(&mut self, key: &TabKey, phase: Phase, now: i64, up: &mut Update) {
        if phase.is_running() {
            let run = match self.run.take() {
                Some(mut run) => {
                    run.state = phase;
                    run
                }
                None => self.make_run(key, phase, now),
            };
            up.history.push(HistoryEvent::Started(run.clone()));
            self.run = Some(run);
        } else if let Some(run) = self.finish_run(phase, now) {
            up.history.push(HistoryEvent::Finished(run));
        } else if matches!(phase, Phase::Done | Phase::Error) {
            // One-shot report without a working phase: zero-length run.
            let mut run = self.make_run(key, phase, now);
            run.ended_ms = Some(now);
            self.last_duration_ms = Some(0);
            up.history.push(HistoryEvent::Finished(run));
        }
    }
}
