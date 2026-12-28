//! Os outros painéis de uma aba (splits feitos em outro client): o que o
//! Rex conta do bloco de cada um (processo, pasta, título, app) vai para
//! o painel e refaz o ícone dele, para a lateral desenhar o ícone
//! empilhado. Estado de agente e avisos seguem só o painel focado.

use exodus_proto::event::block::ProgramStatusRecord;
use exodus_proto::{BlockEvent, BlockId, SessionId};

use super::Effect;
use super::agents::report;
use super::icons::{foreground, tab_pwd};
use super::net::BlockInfo;
use super::{AgentState, Tab, Workspace};

impl Workspace {
    /// O painel (não focado) do bloco `block`, se houver.
    fn pane_mut(&mut self, host: &str, session: &SessionId, block: &BlockId) -> Option<&mut Tab> {
        let h = self.hosts.iter_mut().find(|h| h.id == host)?;
        let s = h.sessions.iter_mut().find(|s| s.id == *session)?;
        s.tabs
            .iter_mut()
            .flat_map(|t| t.panes.iter_mut())
            .find(|p| p.block.as_ref() == Some(block))
    }

    /// Evento de um bloco que não é o focado de nenhuma aba.
    pub(super) fn pane_event(
        &mut self,
        host: &str,
        session: &SessionId,
        block: &BlockId,
        event: &BlockEvent,
    ) -> Vec<Effect> {
        let Some(pane) = self.pane_mut(host, session, block) else {
            return Vec::new();
        };
        match event {
            BlockEvent::ProcessChanged(p) => pane.process = p.foreground.as_ref().map(foreground),
            BlockEvent::PwdChanged(p) => pane.cwd = tab_pwd(host, &p.pwd),
            BlockEvent::TitleChanged(t) => t.title.clone_into(&mut pane.title),
            BlockEvent::ProgramStatusChanged(s) if s.id.is_empty() => {
                pane.app = report(&s.id, &s.record).app;
                pane.agent = pane_state(&s.record.state);
            }
            BlockEvent::ProgramStatusRemoved(r) if r.ids.iter().any(String::is_empty) => {
                pane.app = None;
                pane.agent = None;
            }
            _ => return Vec::new(),
        }
        let dir_changed = matches!(
            event,
            BlockEvent::ProcessChanged(_) | BlockEvent::PwdChanged(_)
        );
        self.redetect_pane(host, session, block, dir_changed)
    }

    /// Resposta de [`super::Effect::FetchInfo`] para um painel.
    pub(super) fn pane_info(&mut self, info: &BlockInfo) -> Vec<Effect> {
        let Some(pane) = self.pane_mut(&info.host, &info.session, &info.block) else {
            return Vec::new();
        };
        if let Ok(p) = &info.process {
            pane.process = p.foreground.as_ref().map(foreground);
            if p.home.is_some() {
                pane.home.clone_from(&p.home);
            }
        }
        if let Ok(p) = &info.pwd {
            pane.cwd = p.pwd.as_deref().and_then(|d| tab_pwd(&info.host, d));
        }
        if let Ok(t) = &info.title {
            t.title.clone_into(&mut pane.title);
        }
        if let Ok(s) = &info.status {
            pane.app = root_app(s);
            pane.agent = root(s).and_then(|r| pane_state(&r.state));
        }
        self.redetect_pane(&info.host, &info.session, &info.block, false)
    }

    /// Refaz o ícone dos painéis do host parados em `path` (a listagem
    /// da pasta chegou).
    pub(super) fn redetect_panes_in(&mut self, host: &str, path: &str) -> Vec<Effect> {
        let mut found = Vec::new();
        for h in self.hosts.iter().filter(|h| h.id == host) {
            for s in &h.sessions {
                for p in s.tabs.iter().flat_map(|t| &t.panes) {
                    if pane_cwd(p) == Some(path)
                        && let Some(b) = &p.block
                    {
                        found.push((s.id.clone(), b.clone()));
                    }
                }
            }
        }
        found
            .iter()
            .flat_map(|(s, b)| self.redetect_pane(host, s, b, false))
            .collect()
    }

    fn redetect_pane(
        &mut self,
        host: &str,
        session: &SessionId,
        block: &BlockId,
        dir_changed: bool,
    ) -> Vec<Effect> {
        let Some(mut pane) = self.pane_mut(host, session, block).map(|p| p.clone()) else {
            return Vec::new();
        };
        if dir_changed && let Some(dir) = pane_cwd(&pane) {
            self.icons.invalidate(host, dir);
        }
        let (detection, wanted) = self.icons.detect(host, &pane);
        pane.detection = detection;
        if let Some(p) = self.pane_mut(host, session, block) {
            p.detection = pane.detection;
        }
        wanted
            .map(|path| Effect::ListDir {
                host: host.to_owned(),
                session: session.clone(),
                block: block.clone(),
                path,
            })
            .into_iter()
            .collect()
    }
}

/// O `app` do registro raiz (sem id) do `program_status`.
fn root(records: &[ProgramStatusRecord]) -> Option<&ProgramStatusRecord> {
    records
        .iter()
        .find(|r| r.id.as_deref().is_none_or(str::is_empty))
}

fn root_app(records: &[ProgramStatusRecord]) -> Option<String> {
    root(records).and_then(|r| report("", r).app)
}

/// O estado de um painel que não é o focado, direto do Rex (sem o
/// rastreador): trabalhando, esperando ou com erro. "Terminou" não fica,
/// porque ninguém marca o painel como visto.
fn pane_state(state: &str) -> Option<AgentState> {
    AgentState::parse(state).filter(|s| *s != AgentState::Done)
}

fn pane_cwd(tab: &Tab) -> Option<&str> {
    tab.cwd
        .as_deref()
        .or_else(|| tab.process.as_ref().and_then(|p| p.cwd.as_deref()))
}
