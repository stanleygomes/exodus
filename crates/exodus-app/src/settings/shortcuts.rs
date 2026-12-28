//! A tela Atalhos sem GPUI (PLAN §7.5): o mapa efetivo em linhas
//! agrupadas, com busca, marca de personalizado, conflito e a linha TOML
//! para copiar. Trocar é clicando na tecla (`keys_page`) ou à mão no
//! `[keybindings]` do `config.toml`.

use crate::i18n::join_and;
use exodus_core::config::{Warning, WarningKind};
use exodus_core::keymap::{Action, EditorAction, Issue, Key, Keymap};

/// Grupo da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Abas.
    Tabs,
    /// Painéis da aba (multiplexador).
    Panes,
    /// Sessões, busca global e agentes.
    Sessions,
    /// Terminal: buscar, copiar, colar, fonte.
    Terminal,
    /// Janela: lateral, painel, configurações.
    Window,
    /// Editor de arquivos (só com o foco nele).
    Editor,
}

impl Group {
    /// Todos, na ordem da tela.
    pub const ALL: [Self; 6] = [
        Self::Tabs,
        Self::Panes,
        Self::Sessions,
        Self::Terminal,
        Self::Window,
        Self::Editor,
    ];

    /// Título do grupo.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Tabs => t!("settings.keys.group.tabs"),
            Self::Panes => t!("settings.keys.group.panes"),
            Self::Sessions => t!("settings.keys.group.sessions"),
            Self::Terminal => t!("settings.keys.group.terminal"),
            Self::Window => t!("settings.keys.group.window"),
            Self::Editor => t!("settings.keys.group.editor"),
        }
    }
}

/// Uma linha: uma ação numa tecla (ou sem tecla).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Grupo.
    pub group: Group,
    /// A ação.
    pub action: Action,
    /// O que faz, em português.
    pub label: String,
    /// Tecla para mostrar (`Ctrl+Shift+T`); `None` = sem tecla.
    pub key: Option<String>,
    /// A mesma tecla, para trocar ou desligar.
    pub chord: Option<Key>,
    /// Linha para colar no `[keybindings]`.
    pub toml: String,
    /// Difere do padrão.
    pub customized: bool,
    /// Atalho padrão desligado com `none`.
    pub disabled: bool,
    /// Conflito nesta tecla (texto do aviso).
    pub conflict: Option<String>,
}

/// Grupo de cada ação.
#[must_use]
pub const fn group(action: Action) -> Group {
    match action {
        Action::TabNew
        | Action::TabClose
        | Action::TabReopen
        | Action::TabNext
        | Action::TabPrev
        | Action::TabGoto(_) => Group::Tabs,
        Action::PaneSplitRight
        | Action::PaneSplitDown
        | Action::PaneClose
        | Action::PaneZoom
        | Action::PaneFocusLeft
        | Action::PaneFocusRight
        | Action::PaneFocusUp
        | Action::PaneFocusDown
        | Action::PaneResizeLeft
        | Action::PaneResizeRight
        | Action::PaneResizeUp
        | Action::PaneResizeDown => Group::Panes,
        Action::SessionNew
        | Action::SessionSwitch
        | Action::FileQuickOpen
        | Action::AgentNextWaiting => Group::Sessions,
        Action::TerminalFind
        | Action::Copy
        | Action::Paste
        | Action::FontBigger
        | Action::FontSmaller
        | Action::FontReset => Group::Terminal,
        Action::SidebarToggle | Action::PanelToggle | Action::Settings | Action::None => {
            Group::Window
        }
        Action::Editor(_) => Group::Editor,
    }
}

/// O que a ação faz, no idioma da interface.
#[must_use]
pub fn label(action: Action) -> String {
    let text = match action {
        Action::TabGoto(n) => return t!("action.tab_goto", n = n),
        Action::Editor(e) => editor_label(e),
        Action::TabNew => t!("action.tab_new"),
        Action::TabClose => t!("action.tab_close"),
        Action::PaneSplitRight => t!("action.pane_split_right"),
        Action::PaneSplitDown => t!("action.pane_split_down"),
        Action::PaneClose => t!("action.pane_close"),
        Action::PaneZoom => t!("action.pane_zoom"),
        Action::PaneFocusLeft => t!("action.pane_focus_left"),
        Action::PaneFocusRight => t!("action.pane_focus_right"),
        Action::PaneFocusUp => t!("action.pane_focus_up"),
        Action::PaneFocusDown => t!("action.pane_focus_down"),
        Action::PaneResizeLeft => t!("action.pane_resize_left"),
        Action::PaneResizeRight => t!("action.pane_resize_right"),
        Action::PaneResizeUp => t!("action.pane_resize_up"),
        Action::PaneResizeDown => t!("action.pane_resize_down"),
        Action::TabReopen => t!("action.tab_reopen"),
        Action::TabNext => t!("action.tab_next"),
        Action::TabPrev => t!("action.tab_prev"),
        Action::SessionNew => t!("action.session_new"),
        Action::SessionSwitch => t!("action.session_switch"),
        Action::FileQuickOpen => t!("action.file_quick_open"),
        Action::AgentNextWaiting => t!("action.agent_next_waiting"),
        Action::TerminalFind => t!("action.terminal_find"),
        Action::Copy => t!("action.copy"),
        Action::Paste => t!("action.paste"),
        Action::FontBigger => t!("action.font_bigger"),
        Action::FontSmaller => t!("action.font_smaller"),
        Action::FontReset => t!("action.font_reset"),
        Action::SidebarToggle => t!("action.sidebar_toggle"),
        Action::PanelToggle => t!("action.panel_toggle"),
        Action::Settings => t!("action.settings"),
        Action::None => t!("action.none"),
    };
    text.to_owned()
}

fn editor_label(action: EditorAction) -> &'static str {
    use EditorAction as E;
    match action {
        E::Save => t!("action.editor.save"),
        E::Undo => t!("action.editor.undo"),
        E::Redo => t!("action.editor.redo"),
        E::Find => t!("action.editor.find"),
        E::Replace => t!("action.editor.replace"),
        E::GotoLine => t!("action.editor.goto_line"),
        E::SelectNext => t!("action.editor.select_next"),
        E::ToggleComment => t!("action.editor.toggle_comment"),
        E::MoveLineUp => t!("action.editor.move_line_up"),
        E::MoveLineDown => t!("action.editor.move_line_down"),
        E::CopyLineUp => t!("action.editor.copy_line_up"),
        E::CopyLineDown => t!("action.editor.copy_line_down"),
        E::Outdent => t!("action.editor.outdent"),
        E::ToggleWrap => t!("action.editor.toggle_wrap"),
        E::Format => t!("action.editor.format"),
        E::MarkdownPreview => t!("action.editor.markdown_preview"),
        E::DocStart => t!("action.editor.doc_start"),
        E::DocEnd => t!("action.editor.doc_end"),
        E::WordLeft => t!("action.editor.word_left"),
        E::WordRight => t!("action.editor.word_right"),
        E::LineStart => t!("action.editor.line_start"),
        E::LineEnd => t!("action.editor.line_end"),
        E::PageUp => t!("action.editor.page_up"),
        E::PageDown => t!("action.editor.page_down"),
    }
}

/// `ctrl+shift+t` → `Ctrl+Shift+T`.
#[must_use]
pub fn pretty(key: &Key) -> String {
    pretty_text(&key.to_string())
}

/// [`pretty`] para uma tecla escrita à mão (a do VS Code, por exemplo).
#[must_use]
pub fn pretty_text(key: &str) -> String {
    key.split('+')
        .map(|part| match part {
            "pageup" => "PageUp".to_owned(),
            "pagedown" => "PageDown".to_owned(),
            _ => {
                let mut c = part.chars();
                c.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(c).collect::<String>()
                })
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Todas as linhas, na ordem das ações (padrão primeiro).
#[must_use]
pub fn rows(keymap: &Keymap) -> Vec<Row> {
    let conflicts: Vec<(Key, String)> = keymap
        .issues()
        .iter()
        .filter_map(|i| match i {
            Issue::Conflict { key, .. } => Some((*key, issue_text(i))),
            _ => None,
        })
        .collect();
    let conflict_on = |k: &Key| {
        conflicts
            .iter()
            .find(|(c, _)| c == k)
            .map(|(_, t)| t.clone())
    };
    let mut out = Vec::new();
    for action in Action::all().into_iter().filter(|a| *a != Action::None) {
        let base = Row {
            group: group(action),
            action,
            label: label(action),
            key: None,
            chord: None,
            toml: format!("# \"<tecla>\" = \"{action}\""),
            customized: false,
            disabled: false,
            conflict: None,
        };
        let mine = keymap.bindings().iter().filter(|b| {
            b.action == action || (b.action == Action::None && b.default == Some(action))
        });
        let before = out.len();
        for b in mine {
            out.push(Row {
                key: Some(pretty(&b.key)),
                chord: Some(b.key),
                toml: b.to_toml(),
                customized: b.customized,
                disabled: b.action == Action::None,
                conflict: conflict_on(&b.key),
                ..base.clone()
            });
        }
        if out.len() == before {
            out.push(base);
        }
    }
    out
}

/// Linhas que casam com a busca (ação, nome estável ou tecla; sem
/// diferença de maiúsculas).
#[must_use]
pub fn filter<'a>(rows: &'a [Row], query: &str) -> Vec<&'a Row> {
    let q = query.trim().to_lowercase();
    rows.iter()
        .filter(|r| {
            q.is_empty()
                || r.label.to_lowercase().contains(&q)
                || r.action.name().contains(&q)
                || r.key
                    .as_ref()
                    .is_some_and(|k| k.to_lowercase().contains(&q))
        })
        .collect()
}

/// O aviso de um problema do `[keybindings]`, em português.
#[must_use]
pub fn issue_text(issue: &Issue) -> String {
    match issue {
        Issue::InvalidKey { key, error } => {
            t!("settings.keys.issue_invalid_key", key = key, error = error)
        }
        Issue::UnknownAction { key, action } => {
            t!(
                "settings.keys.issue_unknown_action",
                key = key,
                action = action
            )
        }
        Issue::Conflict { key, actions } => {
            let names: Vec<String> = actions.iter().map(|a| a.name()).collect();
            t!(
                "settings.keys.issue_conflict",
                key = pretty(key),
                actions = join_and(&names)
            )
        }
    }
}

/// O aviso da aba do editor com o `config.toml` aberto: os problemas do
/// `[keybindings]` e o TOML quebrado; `None` = nada a avisar.
#[must_use]
pub fn file_notice(issues: &[Issue], warnings: &[Warning]) -> Option<String> {
    let mut lines: Vec<String> = warnings
        .iter()
        .filter(|w| matches!(w.kind, WarningKind::Syntax(_)) || w.path.starts_with("keybindings"))
        .map(crate::i18n::core_text::warning)
        .collect();
    lines.extend(issues.iter().map(issue_text));
    match lines.len() {
        0 => None,
        1 => lines.pop(),
        n => Some(tp!("settings.keys.problems", n, list = lines.join(" · "))),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn map(entries: &[(&str, &str)]) -> Keymap {
        let raw: BTreeMap<String, String> = entries
            .iter()
            .map(|(k, a)| ((*k).to_owned(), (*a).to_owned()))
            .collect();
        Keymap::from_overrides(&raw)
    }

    #[test]
    fn padrao_lista_tudo_agrupado_sem_personalizado() {
        let rows = rows(&Keymap::defaults());
        assert!(rows.iter().all(|r| !r.customized && r.conflict.is_none()));
        let new = rows.iter().find(|r| r.action == Action::TabNew).unwrap();
        assert_eq!(new.key.as_deref(), Some("Ctrl+T"));
        assert_eq!(new.toml, "\"ctrl+t\" = \"tab.new\"");
        let close = rows.iter().find(|r| r.action == Action::PaneClose).unwrap();
        assert_eq!(close.group, Group::Panes);
        let reopen = rows.iter().find(|r| r.action == Action::TabReopen).unwrap();
        assert_eq!(reopen.key.as_deref(), Some("Ctrl+Shift+T"));
        let groups: Vec<Group> = rows.iter().map(|r| r.group).collect();
        assert!(groups.contains(&Group::Window) && groups.contains(&Group::Terminal));
    }

    #[test]
    fn sobrescrever_desligar_e_conflito_aparecem() {
        let km = map(&[
            ("ctrl+shift+y", "tab.new"),
            ("alt+1", "none"),
            ("ctrl+shift+u", "copy"),
            ("Ctrl+Shift+U", "paste"),
            ("ctrl+banana", "tab.new"),
        ]);
        let rows = rows(&km);
        let new: Vec<&Row> = rows.iter().filter(|r| r.action == Action::TabNew).collect();
        assert_eq!(new.len(), 2, "o padrão continua e a nova entra");
        assert!(new[1].customized && new[1].key.as_deref() == Some("Ctrl+Shift+Y"));
        let goto1 = rows
            .iter()
            .find(|r| r.action == Action::TabGoto(1))
            .unwrap();
        assert!(goto1.disabled && goto1.customized);
        assert_eq!(goto1.toml, "\"alt+1\" = \"none\"");
        let texts: Vec<String> = km.issues().iter().map(issue_text).collect();
        let conflict = texts
            .iter()
            .find(|t| t.starts_with("Ctrl+Shift+U:"))
            .unwrap();
        assert!(
            conflict.contains("copy") && conflict.contains("paste"),
            "{conflict}"
        );
        assert!(texts.iter().any(|t| t.contains("tecla inválida")));
    }

    #[test]
    fn busca_por_rotulo_nome_e_tecla() {
        let rows = rows(&Keymap::defaults());
        assert!(filter(&rows, "").len() == rows.len());
        let f = filter(&rows, "FONTE");
        assert_eq!(f.len(), 3);
        assert_eq!(
            filter(&rows, "ctrl+shift+k")[0].action,
            Action::SessionSwitch
        );
        assert_eq!(
            filter(&rows, "agent.next")[0].action,
            Action::AgentNextWaiting
        );
    }
}
