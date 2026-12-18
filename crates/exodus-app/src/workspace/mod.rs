//! Modelo da lateral, sem GPUI: host → sessões → abas, montado com o que o
//! control do Rex conta (`session.list`, `session.attach`/`view`, eventos)
//! e testável sem janela.
//!
//! O modelo não faz rede: cada mudança devolve [`Effect`]s (pedidos que a
//! casca precisa fazer, como reler a view de uma sessão ou listar uma
//! pasta) e a resposta volta por `apply_*`. Assim o mesmo código serve ao
//! app e aos testes contra um server isolado.
//!
//! - [`apply`](self): eventos, views e dados de cada aba.
//! - [`icons`]: ícone da aba pela `exodus_core::detect`.
//! - [`order`]: ordenação (Manual/Nome/Atividade) e arrastar.
//! - [`find`]: índice da busca global (`exodus_core::search`).
//! - [`net`]: pedidos ao control para cada efeito e as ações da lateral.
//! - [`editors`]: abas de editor (locais).
//! - [`agents`]: estado dos agentes (`exodus_core::agents`), atenção,
//!   notificações e histórico.

pub mod agent_list;
mod agent_titles;
pub mod agents;
mod apply;
pub mod dock;
pub mod editors;
pub mod elapsed;
pub mod find;
pub mod icons;
pub mod layout;
pub mod net;
pub mod order;
mod panes;
pub mod requests;
mod view;

use exodus_core::detect::{Detection, ForegroundProcess};
use exodus_proto::{BlockId, SessionId, WindowId};

pub use agents::{AgentInfo, AgentOutput};
pub use apply::Effect;

/// Prefixo do ID de aba local (editor, M12): o Rex não conhece essas
/// abas, então elas nunca vão em pedidos ao server.
pub const LOCAL_PREFIX: &str = "local:";

/// Identifica uma aba em qualquer host.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TabKey {
    /// Host (`id` do modelo; `local` para o socket local).
    pub host: String,
    /// Sessão.
    pub session: SessionId,
    /// Janela (aba) do Rex.
    pub window: WindowId,
}

impl TabKey {
    /// Aba só deste client (editor), fora do Rex?
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.window.as_str().starts_with(LOCAL_PREFIX)
    }
}

/// Tipo de aba. As de terminal vêm do Rex (janelas); as de editor (M12)
/// são locais, guardadas em `~/.local/state/exodus/` ([`editors`]), com
/// `window` começando por [`LOCAL_PREFIX`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabKind {
    /// Terminal do Rex.
    Terminal,
    /// Editor local de um arquivo.
    Editor {
        /// Caminho do arquivo.
        path: String,
        /// Mudança não salva (● na lateral).
        modified: bool,
    },
}

/// Estado do agente na aba (`program_status`, OSC 7501).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    /// Trabalhando.
    Working,
    /// Esperando o usuário.
    Blocked,
    /// Terminou.
    Done,
    /// Deu erro.
    Error,
}

impl AgentState {
    /// Do texto do `state`; `idle`/desconhecido = nenhum.
    #[must_use]
    pub fn parse(state: &str) -> Option<Self> {
        match state {
            "working" => Some(Self::Working),
            "blocked" => Some(Self::Blocked),
            "done" => Some(Self::Done),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

/// Uma aba (janela do Rex) e o que a lateral mostra dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    /// Janela do Rex (ou ID local, se for editor).
    pub window: WindowId,
    /// Terminal ou editor.
    pub kind: TabKind,
    /// Rótulo da janela.
    pub label: String,
    /// Bloco que recebe digitação (o Linux mostra só o focado).
    pub block: Option<BlockId>,
    /// Título do terminal (OSC 0/2).
    pub title: String,
    /// Pasta do shell (`pwd_changed`), já sem `file://`.
    pub cwd: Option<String>,
    /// Home do programa (para o `~`).
    pub home: Option<String>,
    /// Processo em primeiro plano.
    pub process: Option<ForegroundProcess>,
    /// `app` do último `program_status`.
    pub app: Option<String>,
    /// Estado do agente.
    pub agent: Option<AgentState>,
    /// Bell ou fim não visto (ponto azul).
    pub unseen: bool,
    /// Momento (ms) da última mudança de estado relevante.
    pub last_activity_ms: Option<i64>,
    /// Motivo, mensagem e tempos do agente.
    pub agent_info: AgentInfo,
    /// Ícone, nome e caminho da linha.
    pub detection: Detection,
    /// A árvore de painéis da janela (o layout `tiled` do Rex); `None`
    /// nos painéis de `panes` e nas abas de editor.
    pub layout: Option<layout::PaneLayout>,
    /// Painel maximizado (`zoom_block`), se houver.
    pub zoomed: Option<BlockId>,
    /// Título que o agente deu à conversa num arquivo dele (Antigravity;
    /// ver `exodus_core::agent_title`), quando o terminal não tem.
    pub agent_title: Option<String>,
    /// Os outros painéis da janela (splits feitos em outro client), na
    /// ordem do layout: cada um com o que se sabe do bloco dele (o ícone
    /// empilhado da lateral). Vazio = um painel só.
    pub panes: Vec<Self>,
    /// Posição do painel focado no layout da janela (entre os `panes`):
    /// a barra de painéis mostra todos na ordem do layout, sem pular
    /// quando o foco muda.
    pub focus_pos: usize,
}

impl Tab {
    /// Todos os painéis da janela na ordem do layout (o focado incluso).
    #[must_use]
    pub fn layout_panes(&self) -> Vec<&Self> {
        let at = self.focus_pos.min(self.panes.len());
        let mut all: Vec<&Self> = self.panes.iter().collect();
        all.insert(at, self);
        all
    }
}

/// Uma sessão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// ID no Rex.
    pub id: SessionId,
    /// Rótulo.
    pub label: String,
    /// Revisão da última view aplicada.
    pub revision: u64,
    /// Aba ativa no server.
    pub active_window: Option<WindowId>,
    /// Abas na ordem do server (a ordem manual).
    pub tabs: Vec<Tab>,
    /// Recolhida na lateral.
    pub collapsed: bool,
}

/// Estado da conexão com o host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostStatus {
    /// Conectando.
    Connecting,
    /// Conectado.
    Online,
    /// Caiu (o texto diz por quê); tentando de novo.
    Offline(String),
    /// Recusou de um jeito que não passa sozinho (permissão, certificado,
    /// versão); tenta de novo bem devagar.
    Error(String),
}

/// Uma máquina.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// ID estável no modelo.
    pub id: String,
    /// Nome mostrado.
    pub label: String,
    /// Estado da conexão.
    pub status: HostStatus,
    /// Sessões na ordem do server.
    pub sessions: Vec<Session>,
    /// Recolhido na lateral.
    pub collapsed: bool,
}

/// Todas as máquinas e o cache de pastas da detecção.
#[derive(Debug, Default)]
pub struct Workspace {
    /// Hosts na ordem manual.
    pub hosts: Vec<Host>,
    icons: icons::IconState,
    agents: agents::Agents,
    /// Abas de editor cuja sessão sumiu sem outra no host para recebê-las
    /// (com a chave antiga): esperam uma sessão do host (`editors`).
    stranded: Vec<(TabKey, Tab)>,
}

impl Workspace {
    /// Modelo vazio.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Acrescenta um host (sem sessões, conectando). Repetido = ignora.
    pub fn add_host(&mut self, id: &str, label: &str) {
        if self.host(id).is_none() {
            self.hosts.push(Host {
                id: id.to_owned(),
                label: label.to_owned(),
                status: HostStatus::Connecting,
                sessions: Vec::new(),
                collapsed: false,
            });
        }
    }

    /// Tira o host (e o estado das abas dele). Inexistente = nada.
    pub fn remove_host(&mut self, id: &str) {
        self.set_sessions(id, &[]);
        self.hosts.retain(|h| h.id != id);
    }

    /// Troca o nome mostrado do host.
    pub fn rename_host(&mut self, id: &str, label: &str) {
        if let Some(h) = self.host_mut(id) {
            label.clone_into(&mut h.label);
        }
    }

    /// O host `id`.
    #[must_use]
    pub fn host(&self, id: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id == id)
    }

    fn host_mut(&mut self, id: &str) -> Option<&mut Host> {
        self.hosts.iter_mut().find(|h| h.id == id)
    }

    /// Muda o estado da conexão do host.
    pub fn set_status(&mut self, host: &str, status: HostStatus) {
        if let Some(h) = self.host_mut(host) {
            h.status = status;
        }
    }

    /// A sessão `id` do host.
    #[must_use]
    pub fn session(&self, host: &str, id: &SessionId) -> Option<&Session> {
        self.host(host)?.sessions.iter().find(|s| s.id == *id)
    }

    /// Põe as abas da sessão na ordem `order` (arraste aplicado antes da
    /// resposta do server; a próxima view manda de novo). Abas fora da
    /// lista ficam no fim.
    pub fn reorder_tabs(&mut self, host: &str, id: &SessionId, order: &[WindowId]) {
        if let Some(s) = self.session_mut(host, id) {
            s.tabs.sort_by_key(|t| {
                order
                    .iter()
                    .position(|w| *w == t.window)
                    .unwrap_or(usize::MAX)
            });
        }
    }

    fn session_mut(&mut self, host: &str, id: &SessionId) -> Option<&mut Session> {
        self.host_mut(host)?
            .sessions
            .iter_mut()
            .find(|s| s.id == *id)
    }

    /// A aba `key`.
    #[must_use]
    pub fn tab(&self, key: &TabKey) -> Option<&Tab> {
        let s = self.session(&key.host, &key.session)?;
        s.tabs.iter().find(|t| t.window == key.window)
    }

    /// A aba que mostra o bloco `block`.
    #[must_use]
    pub fn tab_of_block(&self, host: &str, session: &SessionId, block: &BlockId) -> Option<TabKey> {
        let s = self.session(host, session)?;
        let tab = s.tabs.iter().find(|t| t.block.as_ref() == Some(block))?;
        Some(TabKey {
            host: host.to_owned(),
            session: session.clone(),
            window: tab.window.clone(),
        })
    }

    /// Todas as abas, na ordem do modelo.
    #[must_use]
    pub fn all_tabs(&self) -> Vec<TabKey> {
        let mut out = Vec::new();
        for h in &self.hosts {
            for s in &h.sessions {
                out.extend(s.tabs.iter().map(|t| TabKey {
                    host: h.id.clone(),
                    session: s.id.clone(),
                    window: t.window.clone(),
                }));
            }
        }
        out
    }

    /// A aba ganhou o foco: com a janela ativa conta como vista (apaga o
    /// ponto azul e o ✓); com a janela inativa, só quando ela voltar.
    pub fn mark_seen(&mut self, key: &TabKey) {
        let active = self.agents.window_active();
        self.set_focus(Some(key), active);
    }

    /// A aba focada e se a janela está ativa: aba focada em janela ativa
    /// conta como vista (some o ponto azul e o ✓).
    pub fn set_focus(&mut self, key: Option<&TabKey>, window_active: bool) {
        self.agents.set_focus(key, window_active);
        for key in self.all_tabs() {
            let Self { hosts, agents, .. } = self;
            if let Some(tab) = apply::find_tab_mut(hosts, &key) {
                agents.resync(&key, tab);
            }
        }
    }

    /// Recolhe ou abre um host.
    pub fn toggle_host(&mut self, host: &str) {
        if let Some(h) = self.host_mut(host) {
            h.collapsed = !h.collapsed;
        }
    }

    /// Recolhe ou abre uma sessão.
    pub fn toggle_session(&mut self, host: &str, id: &SessionId) {
        if let Some(s) = self.session_mut(host, id) {
            s.collapsed = !s.collapsed;
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_agents;
#[cfg(test)]
mod tests_editors;
#[cfg(test)]
mod tests_panes;
#[cfg(test)]
mod tests_sessions;
