//! Busca global (Ctrl+Shift+K) sobre abas e sessões de todos os hosts,
//! com `exodus_core::search`. As notas entram na hora em que a busca
//! abre (`crate::notes::index`).

use exodus_core::search::{Index, Item, TabInfo};
use exodus_proto::{SessionId, WindowId};

use super::order::{display_name, tab_level};
use super::{TabKey, Workspace};
use exodus_core::sort::ActivityLevel;

/// Separa as partes do ID de um resultado (não aparece em IDs do Rex).
const SEP: char = '\u{1f}';

/// O que um resultado abre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// Uma aba.
    Tab(TabKey),
    /// Uma sessão (abre a aba ativa dela, ou a primeira).
    Session {
        /// Host.
        host: String,
        /// Sessão.
        session: SessionId,
    },
}

impl Target {
    /// ID usado no índice.
    #[must_use]
    pub fn encode(&self) -> String {
        match self {
            Self::Tab(k) => format!("{}{SEP}{}{SEP}{}", k.host, k.session, k.window),
            Self::Session { host, session } => format!("{host}{SEP}{session}"),
        }
    }

    /// Volta do ID do índice.
    #[must_use]
    pub fn decode(id: &str) -> Option<Self> {
        let parts: Vec<&str> = id.split(SEP).collect();
        match parts.as_slice() {
            [host, session, window] => Some(Self::Tab(TabKey {
                host: (*host).to_owned(),
                session: SessionId((*session).to_owned()),
                window: WindowId((*window).to_owned()),
            })),
            [host, session] => Some(Self::Session {
                host: (*host).to_owned(),
                session: SessionId((*session).to_owned()),
            }),
            _ => None,
        }
    }
}

/// Índice com todas as abas e sessões do modelo.
#[must_use]
pub fn index(ws: &Workspace) -> Index {
    let mut items = Vec::new();
    for host in &ws.hosts {
        for session in &host.sessions {
            let target = Target::Session {
                host: host.id.clone(),
                session: session.id.clone(),
            };
            items.push(Item::session(&target.encode(), &session.label, &host.label));
            for tab in &session.tabs {
                let key = TabKey {
                    host: host.id.clone(),
                    session: session.id.clone(),
                    window: tab.window.clone(),
                };
                let agent = matches!(tab.detection.source, exodus_core::detect::Source::Agent)
                    .then(|| tab.detection.title.clone());
                items.push(Item::tab(&TabInfo {
                    id: Target::Tab(key).encode(),
                    name: display_name(tab).to_owned(),
                    title: tab.title.clone(),
                    folder: tab.detection.path.clone(),
                    agent,
                    session: session.label.clone(),
                    host: host.label.clone(),
                    attention: tab_level(tab) == ActivityLevel::Attention,
                }));
            }
        }
    }
    Index::new(items)
}
