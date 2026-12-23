//! Abas de editor no modelo da lateral: locais (o Rex não as conhece),
//! com ícone da linguagem e o "modificado" (●). Sem GPUI.
//!
//! Sessão que some (destruída, fora da lista, host removido) não leva as
//! abas de editor junto: elas vão para outra sessão do mesmo host ou
//! esperam uma ([`Workspace::stranded`]). Nunca para outro host: o
//! caminho é do host de origem.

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
            color: color_of(icon).unwrap_or(0x6B7280), // no-theme: cor do ícone
            title: name,
            path: exodus_core::detect::short_path(&dir, home),
            source: Source::Terminal,
        },
        panes: Vec::new(),
        focus_pos: 0,
        layout: None,
        zoomed: None,
        agent_title: None,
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

    /// Troca o lugar mostrado ao lado do nome (a pasta; numa nota,
    /// "Notas").
    pub fn set_place(&mut self, key: &TabKey, place: &str) {
        if let Some(s) = self.session_mut(&key.host, &key.session)
            && let Some(t) = s.tabs.iter_mut().find(|t| t.window == key.window)
        {
            place.clone_into(&mut t.detection.path);
        }
    }

    /// Troca o nome da aba de editor (o título da nota); `true` se mudou.
    pub fn set_label(&mut self, key: &TabKey, label: &str) -> bool {
        let Some(s) = self.session_mut(&key.host, &key.session) else {
            return false;
        };
        match s.tabs.iter_mut().find(|t| t.window == key.window) {
            Some(t) if t.label != label => {
                label.clone_into(&mut t.label);
                label.clone_into(&mut t.detection.title);
                true
            }
            _ => false,
        }
    }

    /// As abas de editor de `path`, em qualquer sessão.
    #[must_use]
    pub fn editors_of(&self, path: &str) -> Vec<TabKey> {
        self.editors()
            .into_iter()
            .filter(|(_, p, _)| p == path)
            .map(|(k, ..)| k)
            .collect()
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

    /// Antes de tirar do host as sessões que não passam em `keep`: as
    /// abas de editor delas vão para o fim da primeira sessão do host que
    /// fica; sem nenhuma, esperam em [`Workspace::stranded`]. Uma vista
    /// modificada nunca some.
    pub(super) fn rescue_editors(&mut self, host: &str, keep: impl Fn(&SessionId) -> bool) {
        let Self {
            hosts, stranded, ..
        } = self;
        let Some(h) = hosts.iter_mut().find(|h| h.id == host) else {
            return;
        };
        let gone: Vec<SessionId> = h
            .sessions
            .iter()
            .filter(|s| !keep(&s.id))
            .map(|s| s.id.clone())
            .collect();
        let mut moved = Vec::new();
        for s in h.sessions.iter_mut().filter(|s| gone.contains(&s.id)) {
            let (eds, rest): (Vec<Tab>, Vec<Tab>) = std::mem::take(&mut s.tabs)
                .into_iter()
                .partition(|t| matches!(t.kind, TabKind::Editor { .. }));
            s.tabs = rest;
            moved.extend(eds.into_iter().map(|t| (s.id.clone(), t)));
        }
        match h.sessions.iter_mut().find(|s| !gone.contains(&s.id)) {
            Some(target) => target.tabs.extend(moved.into_iter().map(|(_, t)| t)),
            None => stranded.extend(moved.into_iter().map(|(session, t)| {
                let key = TabKey {
                    host: host.to_owned(),
                    session,
                    window: t.window.clone(),
                };
                (key, t)
            })),
        }
    }

    /// Põe as abas que esperavam na sessão de antes (se voltou) ou na
    /// primeira do host delas, no fim; `true` se alguma voltou.
    pub fn place_stranded(&mut self) -> bool {
        let Self {
            hosts, stranded, ..
        } = self;
        let before = stranded.len();
        let mut keep = Vec::new();
        for (key, tab) in stranded.drain(..) {
            let target = hosts.iter_mut().find(|h| h.id == key.host).and_then(|h| {
                let back = h.sessions.iter().position(|s| s.id == key.session);
                h.sessions.get_mut(back.unwrap_or(0))
            });
            match target {
                Some(s) => s.tabs.push(tab),
                None => keep.push((key, tab)),
            }
        }
        *stranded = keep;
        stranded.len() != before
    }

    /// As abas de editor esperando sessão, com a chave de antes.
    pub fn stranded(&self) -> impl Iterator<Item = (&TabKey, &str)> {
        self.stranded.iter().filter_map(|(k, t)| match &t.kind {
            TabKind::Editor { path, .. } => Some((k, path.as_str())),
            TabKind::Terminal => None,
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
