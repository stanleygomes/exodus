//! Ordem da lateral (DESIGN.md "Ordenação"): sempre a do server.
//!
//! - Abas: a ordem do server; arrastar vira `session.move_window`.
//! - Sessões: a ordem do server (`session.list`); arrastar vira
//!   `session.move` e sincroniza com os outros clients.

use exodus_core::detect::Source;
use exodus_core::sort::{self, ActivityLevel};
use exodus_proto::{SessionId, WindowId};

use super::{AgentState, Host, Session, Tab};

/// Nome mostrado na linha, como no Rex: o rótulo dado à janela, se
/// houver; senão o título da conversa que o agente guarda num arquivo
/// dele (`agent_title`, como faz o Orca); senão o título que o programa
/// pôs no terminal (OSC 0/2), e o ícone diz quem é; senão o nome da detecção (agente, processo ou
/// shell). Título de shell parado não conta: ele só copia a pasta.
#[must_use]
pub fn display_name(tab: &Tab) -> &str {
    if named(tab) {
        &tab.label
    } else if let Some(t) = &tab.agent_title {
        t
    } else if titled(tab) {
        &tab.title
    } else {
        &tab.detection.title
    }
}

/// A janela tem um rótulo dado por alguém (não o automático do Rex)?
fn named(tab: &Tab) -> bool {
    !tab.label.is_empty() && !is_auto_label(&tab.label, tab.window.as_str())
}

/// O nome da aba é um título (do agente ou do terminal; ver
/// [`display_name`])?
#[must_use]
pub fn titled(tab: &Tab) -> bool {
    let program = matches!(tab.detection.source, Source::Agent | Source::Runtime);
    let terminal = program && !tab.title.is_empty() && tab.title != tab.detection.title;
    !named(tab) && (tab.agent_title.is_some() || terminal)
}

/// O rótulo é o que o Rex põe sozinho numa janela nova (`Window` + o fim
/// do ID, como `Window 698ce153`)? Esse não é nome de ninguém: a linha
/// mostra o agente, o processo ou o shell.
#[must_use]
pub fn is_auto_label(label: &str, window_id: &str) -> bool {
    let Some(suffix) = label.strip_prefix("Window ") else {
        return false;
    };
    suffix.len() == 8
        && suffix.bytes().all(|b| b.is_ascii_hexdigit())
        && (window_id.is_empty() || window_id.replace('-', "").ends_with(suffix))
}

/// Quanto a aba pede de atenção.
#[must_use]
pub fn tab_level(tab: &Tab) -> ActivityLevel {
    match tab.agent {
        Some(AgentState::Blocked | AgentState::Error | AgentState::Done) => {
            ActivityLevel::Attention
        }
        Some(AgentState::Working) => ActivityLevel::Working,
        None if tab.unseen => ActivityLevel::Attention,
        None => ActivityLevel::Idle,
    }
}

/// Resultado de soltar uma aba arrastada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabDrop {
    /// A nova ordem manual.
    pub order: Vec<WindowId>,
    /// `session.move_window(janela, antes_de)` a mandar, na ordem.
    pub moves: Vec<(WindowId, Option<WindowId>)>,
}

/// Arrastar a aba da posição `from` para `to`. `None` se nada muda.
#[must_use]
pub fn plan_tab_drop(session: &Session, from: usize, to: usize) -> Option<TabDrop> {
    let mut order: Vec<WindowId> = session.tabs.iter().map(|t| t.window.clone()).collect();
    if !sort::move_item(&mut order, from, to) {
        return None;
    }
    // Abas locais (editor) não vão ao server: a ordem delas fica no
    // modelo local (M12); o server só reordena as janelas dele.
    let remote = |w: &&WindowId| !w.as_str().starts_with(super::LOCAL_PREFIX);
    let current: Vec<WindowId> = session
        .tabs
        .iter()
        .map(|t| &t.window)
        .filter(remote)
        .cloned()
        .collect();
    let target: Vec<WindowId> = order.iter().filter(remote).cloned().collect();
    let moves = moves_for(&current, &target);
    (!moves.is_empty()).then_some(TabDrop { order, moves })
}

/// Pedidos `move_window` que levam `current` a `target` (mesmos itens):
/// um só se basta mover um item; senão todos para o fim, na ordem.
#[must_use]
pub fn moves_for<T: Clone + PartialEq>(current: &[T], target: &[T]) -> Vec<(T, Option<T>)> {
    if current == target {
        return Vec::new();
    }
    for (pos, item) in target.iter().enumerate() {
        let without =
            |list: &[T]| -> Vec<T> { list.iter().filter(|x| *x != item).cloned().collect() };
        if without(current) == without(target) {
            return vec![(item.clone(), target.get(pos + 1).cloned())];
        }
    }
    target.iter().map(|t| (t.clone(), None)).collect()
}

/// Resultado de soltar uma sessão arrastada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDrop {
    /// `session.move(sessão, antes_de)` a mandar, na ordem.
    pub moves: Vec<(SessionId, Option<SessionId>)>,
}

/// Arrastar a sessão da posição `from` para `to`: os `session.move` que
/// levam a ordem do server à do arraste. `None` se nada muda.
#[must_use]
pub fn plan_session_drop(host: &Host, from: usize, to: usize) -> Option<SessionDrop> {
    let mut target: Vec<SessionId> = host.sessions.iter().map(|s| s.id.clone()).collect();
    if from == to || !sort::move_item(&mut target, from, to) {
        return None;
    }
    let current: Vec<SessionId> = host.sessions.iter().map(|s| s.id.clone()).collect();
    let moves = moves_for(&current, &target);
    (!moves.is_empty()).then_some(SessionDrop { moves })
}

#[cfg(test)]
mod tests {
    use super::{display_name, is_auto_label, titled};
    use exodus_core::detect::Source;

    #[test]
    fn titulo_do_programa_vira_o_nome_e_o_de_shell_nao() {
        let id = exodus_proto::WindowId("window:1".into());
        let mut tab = super::super::editors::editor_tab(id, "/tmp/a.rs", None);
        tab.label = String::new();
        tab.detection.title = "Claude Code".into();
        tab.title = "Contexto rex-linux-client".into();
        tab.detection.source = Source::Agent;
        assert!(titled(&tab));
        assert_eq!(display_name(&tab), "Contexto rex-linux-client");
        tab.detection.source = Source::Terminal;
        assert!(!titled(&tab), "shell parado: o título só copia a pasta");
        assert_eq!(display_name(&tab), "Claude Code");
        tab.detection.source = Source::Agent;
        tab.label = "revisão".into();
        assert_eq!(display_name(&tab), "revisão", "nome dado vence o título");
    }

    #[test]
    fn rotulo_window_id_do_rex_nao_e_nome() {
        let id = "window:01a27048-b129-7b02-a178-51f5af0f0ac0";
        assert!(is_auto_label("Window af0f0ac0", id));
        assert!(!is_auto_label("Window 12345678", id));
        assert!(!is_auto_label("Window af0f0ac0 2", id));
        assert!(!is_auto_label("build", id));
        assert!(is_auto_label("Window 698ce153", ""));
    }
}
