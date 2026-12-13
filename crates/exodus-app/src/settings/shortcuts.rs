//! A tela Atalhos sem GPUI (PLAN §7.5): o mapa efetivo em linhas
//! agrupadas, com busca, marca de personalizado, conflito e a linha TOML
//! para copiar. Edição só pelo `[keybindings]` do `config.toml` na v1.

use exodus_core::config::{Warning, WarningKind};
use exodus_core::keymap::{Action, EditorAction, Issue, Key, Keymap};

/// Grupo da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Abas.
    Tabs,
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
    pub const ALL: [Self; 5] = [
        Self::Tabs,
        Self::Sessions,
        Self::Terminal,
        Self::Window,
        Self::Editor,
    ];

    /// Título do grupo.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Tabs => "Abas",
            Self::Sessions => "Sessões e agentes",
            Self::Terminal => "Terminal",
            Self::Window => "Janela",
            Self::Editor => "Editor (com o foco nele)",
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
        Action::SessionNew | Action::SessionSwitch | Action::AgentNextWaiting => Group::Sessions,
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

/// O que a ação faz, em português.
#[must_use]
pub fn label(action: Action) -> String {
    let text = match action {
        Action::TabGoto(n) => return format!("Ir para a aba {n}"),
        Action::Editor(e) => editor_label(e),
        Action::TabNew => "Nova aba",
        Action::TabClose => "Fechar a aba",
        Action::TabReopen => "Reabrir a última aba fechada",
        Action::TabNext => "Próxima aba",
        Action::TabPrev => "Aba anterior",
        Action::SessionNew => "Nova sessão",
        Action::SessionSwitch => "Busca global",
        Action::AgentNextWaiting => "Próximo agente esperando",
        Action::TerminalFind => "Buscar no terminal",
        Action::Copy => "Copiar a seleção",
        Action::Paste => "Colar",
        Action::FontBigger => "Aumentar a fonte",
        Action::FontSmaller => "Diminuir a fonte",
        Action::FontReset => "Fonte no tamanho padrão",
        Action::SidebarToggle => "Mostrar ou esconder a lateral",
        Action::PanelToggle => "Mostrar ou esconder o painel direito",
        Action::Settings => "Configurações",
        Action::None => "Desligado",
    };
    text.to_owned()
}

const fn editor_label(action: EditorAction) -> &'static str {
    use EditorAction as E;
    match action {
        E::Save => "Salvar o arquivo",
        E::Undo => "Desfazer",
        E::Redo => "Refazer",
        E::Find => "Buscar no arquivo",
        E::Replace => "Buscar e substituir",
        E::GotoLine => "Ir para a linha",
        E::SelectNext => "Selecionar a próxima ocorrência",
        E::ToggleComment => "Comentar ou descomentar",
        E::MoveLineUp => "Mover linhas para cima",
        E::MoveLineDown => "Mover linhas para baixo",
        E::CopyLineUp => "Duplicar linhas acima",
        E::CopyLineDown => "Duplicar linhas abaixo",
        E::Outdent => "Tirar um nível de recuo",
        E::ToggleWrap => "Quebra de linha",
        E::DocStart => "Começo do arquivo",
        E::DocEnd => "Fim do arquivo",
        E::WordLeft => "Palavra anterior",
        E::WordRight => "Próxima palavra",
        E::LineStart => "Começo da linha",
        E::LineEnd => "Fim da linha",
        E::PageUp => "Página acima",
        E::PageDown => "Página abaixo",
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
        Issue::InvalidKey { key, error } => format!("\"{key}\": tecla inválida ({error})"),
        Issue::UnknownAction { key, action } => {
            format!("\"{key}\": ação desconhecida \"{action}\"")
        }
        Issue::Conflict { key, actions } => {
            let names: Vec<String> = actions.iter().map(|a| a.name()).collect();
            format!(
                "{}: {} na mesma tecla; ficou o padrão",
                pretty(key),
                names.join(" e ")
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
        .map(ToString::to_string)
        .collect();
    lines.extend(issues.iter().map(issue_text));
    match lines.len() {
        0 => None,
        1 => lines.pop(),
        n => Some(format!("{n} problemas: {}", lines.join(" · "))),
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
        assert_eq!(new.key.as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(new.toml, "\"ctrl+shift+t\" = \"tab.new\"");
        let reopen = rows.iter().find(|r| r.action == Action::TabReopen).unwrap();
        assert_eq!(reopen.key, None, "sem tecla padrão, mas na lista");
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
        assert_eq!(new.len(), 2, "padrão continua e a nova entra");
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
