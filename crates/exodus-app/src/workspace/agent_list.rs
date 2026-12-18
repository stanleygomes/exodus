//! A lista de agentes da lateral (dono, 2026-12-18, como a do app do Rex
//! no celular): todo painel com agente, de todos os hosts, separado em
//! "precisa de você", "trabalhando" e "concluído", o mais recente
//! primeiro. Sem GPUI: quem desenha é `app/agent_list.rs`.

use super::{AgentState, Tab, TabKey, Workspace};

/// O grupo da lista, na ordem em que aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    /// Esperando o usuário (`blocked`) ou com erro.
    Waiting,
    /// Trabalhando.
    Working,
    /// Terminou ou está parado.
    Done,
}

/// Um agente da lista.
#[derive(Debug, Clone)]
pub struct Entry<'a> {
    /// A aba onde ele está (clicar leva para ela).
    pub key: TabKey,
    /// O painel do agente (o focado ou outro da mesma aba).
    pub tab: &'a Tab,
    /// Nome da sessão.
    pub session: &'a str,
    /// Nome do host.
    pub host: &'a str,
    /// O grupo.
    pub group: Group,
    /// Última mudança (ms), para ordenar e mostrar "há 4 min".
    pub at_ms: Option<i64>,
    /// Terminou e ninguém viu, ou tocou o sino: o ponto azul.
    pub unseen: bool,
}

/// Se o painel tem agente: estado reportado ou ícone de agente.
#[must_use]
pub fn is_agent(tab: &Tab) -> bool {
    tab.agent.is_some() || tab.detection.icon.starts_with("agent.")
}

/// O grupo do painel.
#[must_use]
pub fn group_of(tab: &Tab) -> Group {
    match tab.agent {
        Some(AgentState::Blocked | AgentState::Error) => Group::Waiting,
        Some(AgentState::Working) => Group::Working,
        Some(AgentState::Done) | None => Group::Done,
    }
}

/// Todos os agentes, por grupo e, dentro dele, o mais recente primeiro.
#[must_use]
pub fn entries(ws: &Workspace) -> Vec<Entry<'_>> {
    let mut out = Vec::new();
    for host in &ws.hosts {
        for s in &host.sessions {
            for tab in &s.tabs {
                let key = TabKey {
                    host: host.id.clone(),
                    session: s.id.clone(),
                    window: tab.window.clone(),
                };
                out.extend(
                    tab.layout_panes()
                        .into_iter()
                        .filter(|p| is_agent(p))
                        .map(|p| Entry {
                            key: key.clone(),
                            tab: p,
                            session: &s.label,
                            host: &host.label,
                            group: group_of(p),
                            at_ms: p.last_activity_ms.or(p.agent_info.since_ms),
                            unseen: p.unseen || p.agent == Some(AgentState::Done),
                        }),
                );
            }
        }
    }
    out.sort_by(|a, b| a.group.cmp(&b.group).then(b.at_ms.cmp(&a.at_ms)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(icon: &'static str, agent: Option<AgentState>, at: i64) -> Tab {
        let id = exodus_proto::WindowId("window:x".to_owned());
        let mut t = crate::workspace::editors::editor_tab(id, "/x", None);
        t.kind = crate::workspace::TabKind::Terminal;
        t.detection.icon = icon;
        t.agent = agent;
        t.last_activity_ms = Some(at);
        t
    }

    #[test]
    fn so_conta_quem_tem_agente() {
        assert!(is_agent(&tab("agent.claude", None, 0)));
        assert!(is_agent(&tab("terminal", Some(AgentState::Working), 0)));
        assert!(!is_agent(&tab("terminal", None, 0)));
    }

    #[test]
    fn agrupa_pelo_estado() {
        let g = |a| group_of(&tab("agent.claude", a, 0));
        assert_eq!(g(Some(AgentState::Blocked)), Group::Waiting);
        assert_eq!(g(Some(AgentState::Error)), Group::Waiting);
        assert_eq!(g(Some(AgentState::Working)), Group::Working);
        assert_eq!(g(Some(AgentState::Done)), Group::Done);
        assert_eq!(g(None), Group::Done);
    }
}
