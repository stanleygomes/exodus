//! Os títulos de conversa dos agentes que não põem título no terminal
//! (Antigravity; `exodus_core::agent_title`): quais painéis do host
//! local rodam um deles e o título que cada um ganhou.

use exodus_core::agent_title::is_antigravity;
use exodus_proto::BlockId;

use super::{Tab, Workspace};

impl Workspace {
    /// Os painéis do host `host` com Antigravity em primeiro plano:
    /// bloco e pid, na ordem da lateral.
    #[must_use]
    pub fn antigravity_panes(&self, host: &str) -> Vec<(BlockId, u32)> {
        let Some(h) = self.hosts.iter().find(|h| h.id == host) else {
            return Vec::new();
        };
        h.sessions
            .iter()
            .flat_map(|s| &s.tabs)
            .flat_map(|t| std::iter::once(t).chain(&t.panes))
            .filter_map(|t| {
                let p = t.process.as_ref()?;
                (is_antigravity(&p.name)).then_some((t.block.clone()?, p.pid?))
            })
            .collect()
    }

    /// Põe os títulos (`bloco → título`) nos painéis do host `host` e
    /// tira de quem não está na lista. `true` = algo mudou.
    pub fn set_agent_titles(&mut self, host: &str, titles: &[(BlockId, String)]) -> bool {
        let Some(h) = self.hosts.iter_mut().find(|h| h.id == host) else {
            return false;
        };
        let mut changed = false;
        for tab in h.sessions.iter_mut().flat_map(|s| s.tabs.iter_mut()) {
            changed |= apply(tab, titles);
            for pane in &mut tab.panes {
                changed |= apply(pane, titles);
            }
        }
        changed
    }
}

fn apply(tab: &mut Tab, titles: &[(BlockId, String)]) -> bool {
    let new = tab
        .block
        .as_ref()
        .and_then(|b| titles.iter().find(|(k, _)| k == b))
        .map(|(_, t)| t.clone());
    if tab.agent_title == new {
        return false;
    }
    tab.agent_title = new;
    true
}
