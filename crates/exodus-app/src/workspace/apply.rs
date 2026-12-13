//! Aplicar no modelo o que o Rex conta: lista de sessões, views, eventos e
//! os dados de cada aba (processo, pasta, título, status do agente).

use exodus_core::detect::DirItem;
use exodus_proto::control::terminal::ProcessState;
use exodus_proto::event::block::ProgramStatusRecord;
use exodus_proto::{
    BlockEvent, BlockId, Event, SessionEvent, SessionId, SessionSummary, SessionView,
};

use super::icons::{clean_pwd, foreground};
use super::view::{empty_session, rebuild_tabs};
use super::{AgentState, Host, Tab, TabKey, Workspace};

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

/// Agora, em ms desde a época.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn find_tab_mut<'a>(hosts: &'a mut [Host], key: &TabKey) -> Option<&'a mut Tab> {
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
        let Self { hosts, icons } = self;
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
        rebuild_tabs(session, view, icons, host)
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
        let Some(tab) = find_tab_mut(&mut self.hosts, key) else {
            return Vec::new();
        };
        match event {
            BlockEvent::ProcessChanged(p) => tab.process = p.foreground.as_ref().map(foreground),
            BlockEvent::PwdChanged(p) => tab.cwd = Some(clean_pwd(&p.pwd)),
            BlockEvent::TitleChanged(t) => {
                tab.title.clone_from(&t.title);
                return Vec::new();
            }
            BlockEvent::ProgramStatusChanged(s) => set_status(tab, Some(&s.record)),
            BlockEvent::ProgramStatusRemoved(_) => set_status(tab, None),
            BlockEvent::Bell {} | BlockEvent::DesktopNotification(_) => {
                tab.unseen = true;
                tab.last_activity_ms = Some(now_ms());
                return Vec::new();
            }
            _ => return Vec::new(),
        }
        if matches!(
            event,
            BlockEvent::ProcessChanged(_) | BlockEvent::PwdChanged(_)
        ) && let Some(dir) = tab_cwd(tab).map(str::to_owned)
        {
            // Um comando pode ter criado ou apagado o arquivo que dá o ícone.
            self.icons.invalidate(&key.host, &dir);
        }
        self.redetect(key)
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

    /// Resposta de `terminal.program_status` (o último registro vale).
    pub fn apply_status(&mut self, key: &TabKey, records: &[ProgramStatusRecord]) -> Vec<Effect> {
        let Some(tab) = find_tab_mut(&mut self.hosts, key) else {
            return Vec::new();
        };
        set_status(tab, records.last());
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
        let Self { hosts, icons } = self;
        let Some(tab) = find_tab_mut(hosts, key) else {
            return Vec::new();
        };
        let (detection, wanted) = icons.detect(&key.host, tab);
        tab.detection = detection;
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

fn set_status(tab: &mut Tab, record: Option<&ProgramStatusRecord>) {
    let agent = record.and_then(|r| AgentState::parse(&r.state));
    if agent != tab.agent {
        tab.last_activity_ms = Some(now_ms());
    }
    tab.agent = agent;
    tab.app = record.and_then(|r| r.effective_app.clone().or_else(|| r.app.clone()));
}
