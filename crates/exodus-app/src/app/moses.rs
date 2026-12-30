//! O Moses na casca (DESIGN.md § Moses): a linha fixa da lateral, abaixo
//! da busca; a sessão própria dele no host local (`Moses`, fora da árvore),
//! com o agente num terminal na pasta dele e o app do perfil à direita; e o
//! estado vazio enquanto não há agente configurado.
//!
//! A conversa nova nasce digitando o comando no shell da aba (como a
//! retomada depois de reiniciar), com a primeira mensagem pedindo as
//! boas-vindas; voltar à aba não repete.

use exodus_core::moses::{Home, MosesCommand};
use exodus_proto::{BlockId, shell_layout};
use gpui::{Context, Window};
use serde_json::json;

use super::{LOCAL_HOST, Root, TabKey};
use crate::workspace::dock::{Anchor, App, Side};

/// O rótulo da sessão do Moses no Rex (não aparece na árvore da lateral).
pub(super) const SESSION: &str = "Moses"; // no-i18n: nome fixo da sessão

/// A sessão é a do Moses? Sem caixa: a lateral mostra o nome em minúsculas
/// e um rótulo `moses` não pode virar uma sessão solta na árvore.
pub(super) fn is_moses(label: &str) -> bool {
    label.trim().eq_ignore_ascii_case(SESSION)
}

/// A primeira mensagem: as boas-vindas e, se as rotinas rodaram desde a
/// última conversa, o resumo (ele conta ao dar as boas-vindas). Anota a
/// abertura de agora.
fn hello(home: &Home, name: &str) -> String {
    let recap = home.recap(home.opened());
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Err(e) = home.mark_opened(now) {
        tracing::warn!(error = %e, "moses: abertura não anotou");
    }
    let mut out = t!("moses.hello", name = name);
    if recap.is_empty() {
        return out;
    }
    out.push(' ');
    out.push_str(&t!("moses.recap_ran", runs = recap.runs));
    if !recap.failed.is_empty() {
        out.push(' ');
        out.push_str(&t!("moses.recap_failed", names = recap.failed.join(", ")));
    }
    if recap.running > 0 {
        out.push(' ');
        out.push_str(&t!("moses.recap_running", n = recap.running));
    }
    out.push(' ');
    out.push_str(t!("moses.recap_tail"));
    out
}

pub(super) use super::moses_empty::Empty;

/// O estado do Moses na casca.
#[derive(Default)]
pub(super) struct MosesSlot {
    /// O estado vazio na tela (sem configurar, ou o host fora do ar).
    pub(super) empty: Option<Empty>,
    /// A conversa nova a começar quando a aba chegar.
    launch: Option<Launch>,
    /// Abrir assim que der (configurou, trocou de host ou o host voltou).
    want_open: bool,
    /// A pasta no host remoto e a cópia que o perfil mostra.
    pub(super) remote: super::moses_remote::RemoteSlot,
    /// Hosts cuja lista de sessões já chegou desde a última conexão: antes
    /// disso não dá para saber se a sessão do Moses existe (abrir criaria
    /// outra).
    pub(super) loaded: std::collections::HashSet<String>,
}

/// O host do agente pode receber a conversa?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ready {
    /// Conectado e com a lista de sessões.
    Yes,
    /// Conectando, ou a lista ainda não chegou: abre quando der.
    Wait,
    /// Fora do ar (ou saiu da lista).
    Offline,
}

/// Uma conversa nova esperando a aba.
struct Launch {
    /// O host da sessão.
    host: String,
    /// A linha a digitar (local); no remoto, montada depois de preparar.
    line: Option<String>,
}

impl Root {
    /// O host onde o agente roda: o escolhido, ou este computador. Um host
    /// escolhido que ainda não está no modelo (a lista não chegou, ou ele
    /// saiu dela) conta como escolhido: o cartão diz que está fora do ar,
    /// em vez de abrir aqui sem avisar.
    pub(super) fn moses_host(&self) -> String {
        self.config.moses.host().unwrap_or(LOCAL_HOST).to_owned()
    }

    /// O nome do host do agente (o id, se ele não está mais na lista).
    pub(super) fn moses_host_label(&self) -> String {
        let id = self.moses_host();
        self.ws
            .host(&id)
            .map_or_else(|| t!("moses.gone_host").to_owned(), |h| h.label.clone())
    }

    /// O host do agente pode receber a conversa agora?
    fn moses_ready(&self) -> Ready {
        use crate::workspace::HostStatus;
        let id = self.moses_host();
        let Some(host) = self.ws.host(&id) else {
            return Ready::Offline;
        };
        match host.status {
            HostStatus::Online if self.moses.loaded.contains(&id) => Ready::Yes,
            HostStatus::Online | HostStatus::Connecting => Ready::Wait,
            // O Rex daqui volta sozinho; o cartão de "desconectado" é dos
            // outros hosts.
            _ if id == LOCAL_HOST => Ready::Wait,
            _ => Ready::Offline,
        }
    }

    /// A aba do Moses no host dele, se a sessão existe (a ativa, se é dela).
    pub(super) fn moses_tab(&self) -> Option<TabKey> {
        let id = self.moses_host();
        let host = self.ws.host(&id)?;
        let session = host.sessions.iter().find(|s| is_moses(&s.label))?;
        if let Some(active) = self
            .active
            .as_ref()
            .filter(|k| k.host == id && k.session == session.id)
        {
            return Some(active.clone());
        }
        let tab = session
            .tabs
            .iter()
            .find(|t| Some(&t.window) == session.active_window.as_ref())
            .or_else(|| session.tabs.first())?;
        Some(TabKey {
            host: id,
            session: session.id.clone(),
            window: tab.window.clone(),
        })
    }

    /// A tela é do Moses, em qualquer host (o estado vazio conta)?
    fn on_moses_screen(&self) -> bool {
        if self.moses.empty.is_some() {
            return true;
        }
        self.active.as_ref().is_some_and(|k| {
            self.ws
                .session(&k.host, &k.session)
                .is_some_and(|s| is_moses(&s.label))
        })
    }

    /// A aba na tela é a do Moses no host dele (ou o estado vazio)?
    pub(super) fn moses_shown(&self) -> bool {
        self.moses.empty.is_some()
            || self.active.as_ref().is_some_and(|k| {
                k.host == self.moses_host()
                    && self
                        .ws
                        .session(&k.host, &k.session)
                        .is_some_and(|s| is_moses(&s.label))
            })
    }

    /// O clique na linha do Moses.
    pub(super) fn open_moses(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = self.config.moses.command.clone();
        let Ok(cmd) = MosesCommand::parse(&command) else {
            self.moses.empty = Some(Empty::Setup);
            return cx.notify();
        };
        match self.moses_ready() {
            Ready::Yes => {}
            Ready::Wait => {
                self.moses.want_open = true;
                return;
            }
            Ready::Offline => {
                self.moses.empty = Some(Empty::Offline);
                return cx.notify();
            }
        }
        self.moses.empty = None;
        if let Some(key) = self.moses_tab() {
            self.activate(&key, window, cx);
            self.ensure_moses_app(window, cx);
            self.refresh_remote_moses(cx);
            return;
        }
        let host = self.moses_host();
        if host != LOCAL_HOST {
            self.moses.launch = Some(Launch {
                host: host.clone(),
                line: None,
            });
            return self.create_session_with(&host, SESSION, shell_layout(None), cx);
        }
        let Some(home) = self.live.read(cx).store().paths().map(Home::new) else {
            return;
        };
        let name = self.config.moses.name().to_owned();
        let exodus = exodus_cli::moses::self_path();
        let setup = exodus_core::moses::Setup {
            exodus: Some(&exodus),
            agent: &self.config.moses,
        };
        if let Err(e) = home.prepare(&setup) {
            return tracing::warn!(error = %e, "moses: pasta não preparou");
        }
        let skip = self.config.moses.skip_permissions;
        let hello = hello(&home, &name);
        let line = format!("{}\n", cmd.interactive(skip, &hello));
        self.moses.launch = Some(Launch {
            host: LOCAL_HOST.to_owned(),
            line: Some(line),
        });
        let layout = shell_layout(Some(json!({ "cwd": home.dir().to_string_lossy() })));
        self.create_session_with(LOCAL_HOST, SESSION, layout, cx);
    }

    /// Põe o app do perfil à direita, se a aba ainda não tem.
    pub(super) fn ensure_moses_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let has = self
            .active
            .as_ref()
            .and_then(|k| self.dock(k))
            .is_some_and(|d| d.has(App::Moses));
        if !has {
            self.open_app(App::Moses, Anchor::Root, Side::Right, window, cx);
            self.focus_terminal(window, cx);
        }
    }

    /// A cada quadro: começa a conversa nova quando a aba chega, abre o
    /// Moses que acabou de ser configurado (ou cujo host voltou) e passa
    /// os hosts ao perfil.
    pub(super) fn moses_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.moses_host();
        self.moses.remote.start(&host);
        let ready = self.moses_ready();
        if self.moses.empty == Some(Empty::Offline) && ready != Ready::Offline {
            self.moses.want_open = true;
        }
        // Esperando o host, só tenta de novo quando ele estiver pronto.
        if ready == Ready::Yes && std::mem::take(&mut self.moses.want_open) {
            self.open_moses(window, cx);
        }
        self.push_moses_hosts(cx);
        let Some(host) = self.moses.launch.as_ref().map(|l| l.host.clone()) else {
            return;
        };
        let Some(key) = self.moses_tab().filter(|k| self.active.as_ref() == Some(k)) else {
            return;
        };
        let Some(block) = self.ws.tab(&key).and_then(|t| t.block.clone()) else {
            return;
        };
        let Some(launch) = self.moses.launch.take().filter(|_| key.host == host) else {
            return;
        };
        match launch.line {
            Some(line) => self.type_into_moses(&key, &block, &line, cx),
            None => self.start_remote_moses(&key, &block, cx),
        }
        self.ensure_moses_app(window, cx);
    }

    /// Digita `line` no terminal da aba do Moses.
    pub(super) fn type_into_moses(
        &self,
        key: &TabKey,
        block: &BlockId,
        line: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = control.write(&key.session, block, line);
        cx.spawn(async move |_, _| {
            if let Err(e) = fut.await {
                tracing::warn!(error = %e, "moses: não digitou o comando");
            }
        })
        .detach();
    }

    /// O `[moses]` mudou: o perfil mostra o comando, o nome e a foto
    /// novos. Com o estado vazio na tela e agora configurado, abre; com a
    /// tela no Moses e o host trocado, abre o do host novo (a conversa do
    /// outro continua viva lá).
    pub(super) fn moses_config_changed(&mut self, cx: &mut Context<Self>) {
        let config = self.config.moses.clone();
        let configured = MosesCommand::parse(&config.command).is_ok();
        if let Some(view) = self.panel.view.clone() {
            view.update(cx, |p, cx| p.set_moses(config, cx));
        }
        let moved = self.moses.remote.host_changed(&self.moses_host());
        if moved {
            self.moses.launch = None;
            self.show_remote_moses(None, cx);
        }
        if (self.moses.empty.is_some() && configured) || (moved && self.on_moses_screen()) {
            self.moses.want_open = true;
        }
        cx.notify();
    }

    /// Troca o host do agente (`local` = este computador).
    pub(super) fn set_moses_host(&mut self, id: &str, cx: &mut Context<Self>) {
        let host = if id == LOCAL_HOST {
            String::new()
        } else {
            id.to_owned()
        };
        self.live
            .update(cx, |l, cx| l.edit(|c| c.moses.host = host, cx));
    }
}
