//! O que a janela mostra, para a API (`exodus tabs`, `exodus agents`),
//! trazer uma aba (`exodus focus`) e os eventos (`exodus events`): agente
//! que mudou de estado e aba mostrada que mudou.

use std::collections::HashMap;

use exodus_cli::protocol::ApiError;
use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Root;
use crate::ipc::{self, Outcome};
use crate::workspace::order::{display_name, session_order, tab_order};
use crate::workspace::{AgentState, Host, HostStatus, Session, Tab, TabKey, TabKind};

/// O último estado visto, para os eventos saírem só da diferença.
#[derive(Default)]
pub(super) struct Seen {
    agents: HashMap<TabKey, AgentState>,
    active: Option<TabKey>,
}

/// O nome do estado no fio.
pub(crate) fn agent_str(a: AgentState) -> &'static str {
    match a {
        AgentState::Working => "working",
        AgentState::Blocked => "blocked",
        AgentState::Done => "done",
        AgentState::Error => "error",
    }
}

fn status_str(s: &HostStatus) -> &'static str {
    match s {
        HostStatus::Connecting => "connecting",
        HostStatus::Online => "online",
        HostStatus::Offline(_) => "offline",
        HostStatus::Error(_) => "error",
    }
}

fn key_of(h: &Host, s: &Session, t: &Tab) -> TabKey {
    TabKey {
        host: h.id.clone(),
        session: s.id.clone(),
        window: t.window.clone(),
    }
}

/// A aba pelo ID, pelo nome mostrado, pelo rótulo ou pelo título.
fn tab_hit(t: &Tab, want: &str) -> bool {
    want == t.window.as_str()
        || [display_name(t), t.label.as_str(), t.title.as_str()]
            .iter()
            .any(|n| !n.is_empty() && want.eq_ignore_ascii_case(n))
}

fn tab_json(t: &Tab, active: bool) -> Value {
    let (kind, path) = match &t.kind {
        TabKind::Terminal => ("terminal", None),
        TabKind::Editor { path, .. } => ("editor", Some(path.as_str())),
    };
    json!({
        "id": t.window.as_str(),
        "kind": kind,
        "name": display_name(t),
        "title": t.title,
        "cwd": t.cwd,
        "app": t.app,
        "agent": t.agent.map(agent_str),
        "unseen": t.unseen,
        "active": active,
        "path": path,
    })
}

impl Root {
    /// `tabs`: hosts → sessões → abas, na ordem da lateral.
    pub(super) fn api_tabs(&self) -> Value {
        let active = self.active.as_ref();
        let hosts: Vec<Value> = self
            .ws
            .hosts
            .iter()
            .map(|h| {
                let sessions: Vec<Value> = session_order(h, &self.prefs)
                    .into_iter()
                    .map(|si| {
                        let s = &h.sessions[si];
                        let tabs: Vec<Value> = tab_order(s, self.prefs.tabs)
                            .into_iter()
                            .map(|ti| {
                                let t = &s.tabs[ti];
                                tab_json(t, active == Some(&key_of(h, s, t)))
                            })
                            .collect();
                        json!({ "id": s.id.as_str(), "label": s.label, "tabs": tabs })
                    })
                    .collect();
                let status = status_str(&h.status);
                json!({ "id": h.id, "label": h.label, "status": status, "sessions": sessions })
            })
            .collect();
        json!({ "hosts": hosts })
    }

    /// `agents`: as abas com agente.
    pub(super) fn api_agents(&self) -> Value {
        let mut out = Vec::new();
        for h in &self.ws.hosts {
            for s in &h.sessions {
                for t in &s.tabs {
                    let Some(state) = t.agent else { continue };
                    out.push(json!({
                        "host": h.id,
                        "session": s.id.as_str(),
                        "session_label": s.label,
                        "tab": t.window.as_str(),
                        "name": display_name(t),
                        "agent": agent_str(state),
                        "since_ms": t.agent_info.since_ms,
                        "message": t.agent_info.msg,
                    }));
                }
            }
        }
        Value::Array(out)
    }

    /// `focus`: acha a aba (IDs ou nomes), mostra e traz a janela.
    pub(super) fn api_focus(
        &mut self,
        host: Option<&str>,
        session: Option<&str>,
        tab: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Outcome {
        window.activate_window();
        if session.is_none() && tab.is_none() {
            return Ok(Value::Null);
        }
        let key = self
            .find_tab(host, session, tab)
            .ok_or_else(|| ApiError::failed("no such session or tab"))?; // no-i18n: protocolo
        self.want = Some(key.clone());
        cx.notify();
        Ok(self.key_json(&key))
    }

    /// A primeira aba que casa (o host local vem primeiro no modelo).
    fn find_tab(
        &self,
        host: Option<&str>,
        session: Option<&str>,
        tab: Option<&str>,
    ) -> Option<TabKey> {
        let hit = |want: Option<&str>, id: &str, name: &str| {
            want.is_none_or(|w| w == id || w.eq_ignore_ascii_case(name))
        };
        for h in &self.ws.hosts {
            if !hit(host, &h.id, &h.label) {
                continue;
            }
            for s in h
                .sessions
                .iter()
                .filter(|s| hit(session, s.id.as_str(), &s.label))
            {
                let found = match tab {
                    Some(want) => s.tabs.iter().find(|t| tab_hit(t, want)),
                    None => s
                        .active_window
                        .as_ref()
                        .and_then(|w| s.tabs.iter().find(|t| &t.window == w))
                        .or_else(|| s.tabs.first()),
                };
                if let Some(t) = found {
                    return Some(key_of(h, s, t));
                }
            }
        }
        None
    }

    fn key_json(&self, key: &TabKey) -> Value {
        let name = self.ws.tab(key).map(display_name);
        json!({
            "host": key.host,
            "session": key.session.as_str(),
            "tab": key.window.as_str(),
            "name": name,
        })
    }

    /// Depois de cada mudança: manda os eventos da diferença (agente que
    /// mudou, aba mostrada que mudou) e guarda o estado novo.
    pub(super) fn api_events(&mut self) {
        let mut now = HashMap::new();
        for h in &self.ws.hosts {
            for s in &h.sessions {
                for t in &s.tabs {
                    if let Some(a) = t.agent {
                        now.insert(key_of(h, s, t), a);
                    }
                }
            }
        }
        let before = std::mem::replace(&mut self.agent.api_seen.agents, now);
        let moved = self.agent.api_seen.active != self.active;
        self.agent.api_seen.active.clone_from(&self.active);
        if !ipc::has_subscribers() {
            return;
        }
        let mut keys: Vec<&TabKey> = before
            .keys()
            .chain(self.agent.api_seen.agents.keys())
            .collect();
        keys.sort_by(|a, b| {
            (&a.host, &a.session, &a.window).cmp(&(&b.host, &b.session, &b.window))
        });
        keys.dedup();
        for key in keys {
            let (old, new) = (before.get(key), self.agent.api_seen.agents.get(key));
            if old != new && self.ws.tab(key).is_some() {
                let mut ev = self.key_json(key);
                ev["event"] = json!("agent");
                ev["state"] = json!(new.copied().map(agent_str));
                ev["previous"] = json!(old.copied().map(agent_str));
                ipc::emit(&ev);
            }
        }
        if moved && let Some(key) = &self.active {
            let mut ev = self.key_json(key);
            ev["event"] = json!("focus");
            ipc::emit(&ev);
        }
    }
}
