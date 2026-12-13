//! Abas de editor no modelo da lateral: locais (o Rex não as conhece),
//! com ícone da linguagem e o "modificado" (●). Sem GPUI.

use std::path::Path;

use exodus_core::detect::{Detection, Source, color_of};
use exodus_proto::{SessionId, WindowId};

use super::{AgentInfo, LOCAL_PREFIX, Tab, TabKey, TabKind, Workspace};
use crate::editor::lang::{Lang, PLAIN_ICON};

/// O ID local de uma aba de editor nova (`n` único nesta máquina).
#[must_use]
pub fn editor_id(n: u64) -> WindowId {
    WindowId(format!("{LOCAL_PREFIX}editor:{n}"))
}

/// O número de um ID de editor (para não repetir depois de restaurar).
#[must_use]
pub fn editor_number(id: &str) -> Option<u64> {
    id.strip_prefix(LOCAL_PREFIX)?
        .strip_prefix("editor:")?
        .parse()
        .ok()
}

/// Uma aba de editor para `path` (ícone pela linguagem do nome).
#[must_use]
pub fn editor_tab(window: WindowId, path: &str, home: Option<&str>) -> Tab {
    let p = Path::new(path);
    let name = p
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
    let icon = Lang::of_path(p).map_or(PLAIN_ICON, Lang::icon);
    let dir = p
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    Tab {
        window,
        kind: TabKind::Editor {
            path: path.to_owned(),
            modified: false,
        },
        label: name.clone(),
        block: None,
        title: String::new(),
        cwd: None,
        home: None,
        process: None,
        app: None,
        agent: None,
        unseen: false,
        last_activity_ms: None,
        agent_info: AgentInfo::default(),
        detection: Detection {
            icon,
            color: color_of(icon).unwrap_or(0x6B7280),
            title: name,
            path: exodus_core::detect::short_path(&dir, home),
            source: Source::Terminal,
        },
    }
}

impl Workspace {
    /// Põe uma aba de editor na sessão, na posição `pos` (`None` = fim).
    /// Sessão inexistente = nada.
    pub fn add_editor(
        &mut self,
        host: &str,
        session: &SessionId,
        tab: Tab,
        pos: Option<usize>,
    ) -> Option<TabKey> {
        let s = self.session_mut(host, session)?;
        let key = TabKey {
            host: host.to_owned(),
            session: session.clone(),
            window: tab.window.clone(),
        };
        if s.tabs.iter().any(|t| t.window == tab.window) {
            return Some(key);
        }
        let at = pos.unwrap_or(s.tabs.len()).min(s.tabs.len());
        s.tabs.insert(at, tab);
        Some(key)
    }

    /// Tira uma aba local (as do Rex saem pelos eventos dele).
    pub fn remove_local(&mut self, key: &TabKey) {
        if !key.is_local() {
            return;
        }
        if let Some(s) = self.session_mut(&key.host, &key.session) {
            s.tabs.retain(|t| t.window != key.window);
        }
    }

    /// Liga/desliga o ● da aba de editor; `true` se mudou.
    pub fn set_modified(&mut self, key: &TabKey, value: bool) -> bool {
        let Some(s) = self.session_mut(&key.host, &key.session) else {
            return false;
        };
        let tab = s.tabs.iter_mut().find(|t| t.window == key.window);
        match tab.map(|t| &mut t.kind) {
            Some(TabKind::Editor { modified, .. }) if *modified != value => {
                *modified = value;
                true
            }
            _ => false,
        }
    }

    /// A aba de editor de `path` na sessão, se já existe.
    #[must_use]
    pub fn find_editor(&self, host: &str, session: &SessionId, path: &str) -> Option<TabKey> {
        let s = self.session(host, session)?;
        let tab = s
            .tabs
            .iter()
            .find(|t| matches!(&t.kind, TabKind::Editor { path: p, .. } if p == path))?;
        Some(TabKey {
            host: host.to_owned(),
            session: session.clone(),
            window: tab.window.clone(),
        })
    }

    /// Todas as abas de editor: chave, caminho e posição na sessão.
    #[must_use]
    pub fn editors(&self) -> Vec<(TabKey, String, usize)> {
        let mut out = Vec::new();
        for h in &self.hosts {
            for s in &h.sessions {
                for (pos, t) in s.tabs.iter().enumerate() {
                    if let TabKind::Editor { path, .. } = &t.kind {
                        let key = TabKey {
                            host: h.id.clone(),
                            session: s.id.clone(),
                            window: t.window.clone(),
                        };
                        out.push((key, path.clone(), pos));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_e_icone_da_aba() {
        assert_eq!(editor_id(7).as_str(), "local:editor:7");
        assert_eq!(editor_number("local:editor:7"), Some(7));
        assert_eq!(editor_number("window:7"), None);
        let t = editor_tab(editor_id(1), "/h/u/p/main.rs", Some("/h/u"));
        assert_eq!(t.detection.icon, "lang.rust");
        assert_eq!(t.detection.title, "main.rs");
        assert_eq!(t.detection.path, "~/p");
        let t = editor_tab(editor_id(2), "/x/LEIAME", None);
        assert_eq!(t.detection.icon, PLAIN_ICON);
    }
}
