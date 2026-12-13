//! Aplicar no modelo o que o Rex conta: lista de sessões, views, eventos e
//! os dados de cada aba (processo, pasta, título, status do agente).

use exodus_core::detect::DirItem;
use exodus_proto::control::terminal::ProcessState;
use exodus_proto::event::block::ProgramStatusRecord;
use exodus_proto::{
    BlockEvent, BlockId, Event, SessionEvent, SessionId, SessionSummary, SessionView,
};

use super::agents::{AgentOutput, Signal, report};
use super::icons::{clean_pwd, foreground};
use super::view::{empty_session, rebuild_tabs};
use super::{Host, Tab, TabKey, Workspace};

/// Pedido que a casca precisa fazer ao server; a resposta volta por
/// `Workspace::apply_*`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// `session.attach` (passa a receber os eventos) e aplicar a view.
    Attach {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
    },
    /// `session.view` e aplicar.
    FetchView {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
    },
    /// `terminal.process`, `.pwd`, `.title` e `.program_status` do bloco.
    FetchInfo {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
        /// Bloco focado da aba.
        block: BlockId,
    },
    /// `terminal.list_dir` (com arquivos) para a detecção.
    ListDir {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
        /// Bloco que lista (a pasta é vista pelo programa dele).
        block: BlockId,
        /// Pasta.
        path: String,
    },
}

pub(super) fn find_tab_mut<'a>(hosts: &'a mut [Host], key: &TabKey) -> Option<&'a mut Tab> {
    let host = hosts.iter_mut().find(|h| h.id == key.host)?;
    let session = host.sessions.iter_mut().find(|s| s.id == key.session)?;
    session.tabs.iter_mut().find(|t| t.window == key.window)
}

impl Workspace {
    /// A lista completa de sessões do host (`session.list`/`attach_all`):
    /// novas entram (e pedem `Attach`), sumidas saem, as outras ficam.
    pub fn set_sessions(&mut self, host: &str, list: &[SessionSummary]) -> Vec<Effect> {
        let Some(h) = self.host_mut(host) else {
            return Vec::new();
        };
        h.sessions
            .retain(|s| list.iter().any(|l| l.session_id == s.id));
        let mut effects = Vec::new();
        for summary in list {
            match h.sessions.iter_mut().find(|s| s.id == summary.session_id) {
                Some(s) => s.label.clone_from(&summary.label),
                None => h.sessions.push(empty_session(summary)),
            }
            effects.push(Effect::Attach {
                host: host.to_owned(),
                session: summary.session_id.clone(),
            });
        }
        // A ordem manual é a do server (`session.move`).
        h.sessions.sort_by_key(|s| {
            list.iter()
                .position(|l| l.session_id == s.id)
                .unwrap_or(usize::MAX)
        });
        self.prune_agents();
        effects
    }

    /// Move a sessão para antes de `before` (`None` = fim), como o
    /// `session_moved` do server. Também serve para aplicar um arraste antes
    /// da resposta.
    pub fn move_session(&mut self, host: &str, id: &SessionId, before: Option<&SessionId>) {
        let Some(h) = self.host_mut(host) else { return };
        let Some(from) = h.sessions.iter().position(|s| s.id == *id) else {
            return;
        };
        let session = h.sessions.remove(from);
        let at = before
            .and_then(|b| h.sessions.iter().position(|s| s.id == *b))
            .unwrap_or(h.sessions.len());
        h.sessions.insert(at, session);
    }

    /// Aplica uma view (`session.attach`/`session.view`). View mais velha
    /// que a já aplicada é ignorada. Abas novas (ou com outro bloco) pedem
    /// os dados do bloco.
    pub fn apply_view(&mut self, host: &str, view: &SessionView) -> Vec<Effect> {
        let Some(id) = view.session_id.clone() else {
            return Vec::new();
        };
        let Self { hosts, icons, .. } = self;
        let Some(h) = hosts.iter_mut().find(|h| h.id == host) else {
            return Vec::new();
        };
        if !h.sessions.iter().any(|s| s.id == id) {
            let summary = SessionSummary {
                session_id: id.clone(),
                label: view.label.clone(),
            };
            h.sessions.push(empty_session(&summary));
        }
        let Some(session) = h.sessions.iter_mut().find(|s| s.id == id) else {
            return Vec::new();
        };
        if view.revision < session.revision {
            return Vec::new();
        }
        session.revision = view.revision;
        session.active_window.clone_from(&view.active_window_id);
        if !view.label.is_empty() {
            session.label.clone_from(&view.label);
        }
        let fx = rebuild_tabs(session, view, icons, host);
        self.prune_agents();
        fx
    }

    /// Um evento do control (já sem `Gap`/`Closed`, que são da casca).
    pub fn apply_event(&mut self, host: &str, event: &Event) -> Vec<Effect> {
        match event {
            Event::SessionCreated { session } => {
                if let Some(h) = self.host_mut(host)
                    && !h.sessions.iter().any(|s| s.id == session.session_id)
                {
                    h.sessions.push(empty_session(session));
                }
                vec![Effect::Attach {
                    host: host.to_owned(),
                    session: session.session_id.clone(),
                }]
            }
            Event::SessionDestroyed { session_id } => {
                if let Some(h) = self.host_mut(host) {
                    h.sessions.retain(|s| s.id != *session_id);
                }
                self.prune_agents();
                Vec::new()
            }
            Event::SessionMoved {
                session_id,
                before_session_id,
            } => {
                self.move_session(host, session_id, before_session_id.as_ref());
                Vec::new()
            }
            Event::Session { session_id, event } => self.session_event(host, session_id, event),
            _ => Vec::new(),
        }
    }

    fn session_event(&mut self, host: &str, id: &SessionId, event: &SessionEvent) -> Vec<Effect> {
        let fetch = || {
            vec![Effect::FetchView {
                host: host.to_owned(),
                session: id.clone(),
            }]
        };
        if let SessionEvent::Block {
            block_id, event, ..
        } = event
        {
            return match self.tab_of_block(host, id, block_id) {
                Some(key) => self.block_event(&key, event),
                None => Vec::new(),
            };
        }
        let Some(session) = self.session_mut(host, id) else {
            return Vec::new();
        };
        match event {
            SessionEvent::SessionViewChanged { revision } if *revision > session.revision => {
                fetch()
            }
            SessionEvent::WindowCreated { .. } => fetch(),
            SessionEvent::WindowClosed { window_id } => {
                session.tabs.retain(|t| t.window != *window_id);
                self.prune_agents();
                fetch()
            }
            SessionEvent::WindowLabelChanged { window_id, label } => {
                if let Some(t) = session.tabs.iter_mut().find(|t| t.window == *window_id) {
                    t.label.clone_from(label);
                }
                Vec::new()
            }
            SessionEvent::ActiveWindowChanged { window_id } => {
                session.active_window.clone_from(window_id);
                Vec::new()
            }
            SessionEvent::SessionLabelChanged { label } => {
                session.label.clone_from(label);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn block_event(&mut self, key: &TabKey, event: &BlockEvent) -> Vec<Effect> {
        match event {
            BlockEvent::ProcessChanged(p) => {
                if let Some(tab) = find_tab_mut(&mut self.hosts, key) {
                    tab.process = p.foreground.as_ref().map(foreground);
                }
                self.invalidate_dir(key);
                self.redetect(key)
            }
            BlockEvent::PwdChanged(p) => {
                if let Some(tab) = find_tab_mut(&mut self.hosts, key) {
                    tab.cwd = Some(clean_pwd(&p.pwd));
                }
                self.invalidate_dir(key);
                self.redetect(key)
            }
            BlockEvent::TitleChanged(t) => {
                self.apply_title(key, &t.title);
                Vec::new()
            }
            BlockEvent::ProgramStatusChanged(s) => {
                let r = report(&s.id, &s.record);
                if s.id.is_empty() {
                    self.set_app(key, r.app.clone());
                }
                self.feed(key, Signal::Status(r));
                self.redetect(key)
            }
            BlockEvent::ProgramStatusRemoved(r) => {
                if r.ids.iter().any(String::is_empty) {
                    self.set_app(key, None);
                }
                self.feed(key, Signal::Removed(&r.ids));
                self.redetect(key)
            }
            BlockEvent::Bell {} => {
                self.feed(key, Signal::Bell);
                Vec::new()
            }
            BlockEvent::DesktopNotification(d) => {
                let (title, body) = (d.title.as_str(), d.body.as_str());
                self.feed(key, Signal::Desktop { title, body });
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Um comando pode ter criado ou apagado o arquivo que dá o ícone.
    fn invalidate_dir(&mut self, key: &TabKey) {
        let Self { hosts, icons, .. } = self;
        if let Some(dir) = find_tab_mut(hosts, key).and_then(|t| tab_cwd(t).map(str::to_owned)) {
            icons.invalidate(&key.host, &dir);
        }
    }

    fn set_app(&mut self, key: &TabKey, app: Option<String>) {
        if let Some(tab) = find_tab_mut(&mut self.hosts, key) {
            tab.app = app;
        }
    }

    fn feed(&mut self, key: &TabKey, signal: Signal<'_>) {
        let Self { hosts, agents, .. } = self;
        if let Some(tab) = find_tab_mut(hosts, key) {
            agents.feed(key, tab, signal);
        }
    }

    /// Esquece no rastreador as abas que sumiram do modelo.
    fn prune_agents(&mut self) {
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

    /// O `ListDir` não saiu (host sem conexão): libera o pedido.
    pub fn list_dropped(&mut self, host: &str, path: &str) {
        self.icons.dropped(host, path);
    }

    /// Resposta de `terminal.process` do bloco da aba.
    pub fn apply_process(&mut self, key: &TabKey, state: &ProcessState) -> Vec<Effect> {
        let Some(tab) = find_tab_mut(&mut self.hosts, key) else {
            return Vec::new();
        };
        tab.process = state.foreground.as_ref().map(foreground);
        if state.home.is_some() {
            tab.home.clone_from(&state.home);
        }
        self.redetect(key)
    }

    /// Resposta de `terminal.pwd` (`None` = nada reportado).
    pub fn apply_pwd(&mut self, key: &TabKey, pwd: Option<&str>) -> Vec<Effect> {
        let Some(tab) = find_tab_mut(&mut self.hosts, key) else {
            return Vec::new();
        };
        tab.cwd = pwd.map(clean_pwd);
        self.redetect(key)
    }

    /// Resposta de `terminal.title`.
    pub fn apply_title(&mut self, key: &TabKey, title: &str) {
        if let Some(tab) = find_tab_mut(&mut self.hosts, key) {
            title.clone_into(&mut tab.title);
        }
    }

    /// Resposta de `terminal.program_status`: vale o registro raiz (sem
    /// id). Estado de abertura: não notifica.
    pub fn apply_status(&mut self, key: &TabKey, records: &[ProgramStatusRecord]) -> Vec<Effect> {
        let root = records
            .iter()
            .find(|r| r.id.as_deref().is_none_or(str::is_empty));
        let Some(tab) = find_tab_mut(&mut self.hosts, key) else {
            return Vec::new();
        };
        tab.app = root.and_then(|r| report("", r).app);
        self.feed(key, Signal::Initial(root.map(|r| report("", r))));
        self.redetect(key)
    }

    /// Resposta de `terminal.list_dir`: guarda e detecta de novo as abas
    /// do host paradas nessa pasta.
    pub fn apply_listing(
        &mut self,
        host: &str,
        path: &str,
        items: Option<Vec<DirItem>>,
    ) -> Vec<Effect> {
        let ok = items.is_some();
        self.icons.store(host, path, items);
        if !ok {
            return Vec::new();
        }
        let keys: Vec<TabKey> = self
            .all_tabs()
            .into_iter()
            .filter(|k| k.host == host)
            .filter(|k| self.tab(k).is_some_and(|t| tab_cwd(t) == Some(path)))
            .collect();
        keys.iter().flat_map(|k| self.redetect(k)).collect()
    }

    fn redetect(&mut self, key: &TabKey) -> Vec<Effect> {
        let Self {
            hosts,
            icons,
            agents,
        } = self;
        let Some(tab) = find_tab_mut(hosts, key) else {
            return Vec::new();
        };
        let (detection, wanted) = icons.detect(&key.host, tab);
        tab.detection = detection;
        // A pasta vai junto com a próxima execução no histórico.
        let cwd = tab_cwd(tab).map(str::to_owned);
        agents.feed(key, tab, Signal::Cwd(cwd.as_deref()));
        let (Some(path), Some(block)) = (wanted, tab.block.clone()) else {
            return Vec::new();
        };
        vec![Effect::ListDir {
            host: key.host.clone(),
            session: key.session.clone(),
            block,
            path,
        }]
    }
}

fn tab_cwd(tab: &Tab) -> Option<&str> {
    tab.cwd
        .as_deref()
        .or_else(|| tab.process.as_ref().and_then(|p| p.cwd.as_deref()))
}
