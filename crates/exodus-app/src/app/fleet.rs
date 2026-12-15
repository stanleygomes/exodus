//! Várias máquinas na casca (M8): a lista de hosts vem do Rex principal
//! (o local: `hosts.list` na conexão e de novo a cada `hosts_changed` com
//! hash novo), fica em cache no `[hosts]` do config e vira uma conexão por
//! host na lateral. A lógica sem GPUI mora em `crate::fleet`.
//!
//! - Os remotos do cache aparecem já na abertura, mas só conectam depois
//!   do primeiro quadro (`fleet_frame`): não atrasam a janela.
//! - Cada remoto tenta os endereços em ordem; o estado (conectando,
//!   conectado, erro, fora do ar com a próxima tentativa) vai para o
//!   cabeçalho do host e para a tela Hosts.
//! - Edições da tela Hosts viram `hosts.put`/`hosts.remove` no Rex local.

use exodus_core::hosts::{HostCache, HostEdit};
use gpui::{AppContext, Context, Entity, Subscription, Window};

use super::hub::{Dial, HostConn};
use super::{LOCAL_HOST, Root};
use crate::fleet::book::{self, HOSTS_CHANGED};
use crate::fleet::endpoints::{candidates, connect_remote, ordered};
use crate::fleet::ssh;
use crate::fleet::{Change, Connected, HostBook, Remote, Retry, plan};
use crate::settings::host_form::{HostLine, LineKind, Tone};
use crate::settings::hosts::{HostDirectory, HostRequest};
use crate::workspace::HostStatus;

/// Estado da frota na casca.
pub(super) struct Fleet {
    book: HostBook,
    /// Os remotos já podem conectar (passou o primeiro quadro).
    started: bool,
    /// A ponte com a tela Hosts.
    pub directory: Entity<HostDirectory>,
    _sub: Option<Subscription>,
}

impl Fleet {
    pub fn new(cache: HostCache, cx: &mut Context<Root>) -> Self {
        let directory = cx.new(|_| HostDirectory::default());
        let sub = cx.subscribe(&directory, |r: &mut Root, _, req: &HostRequest, cx| {
            let HostRequest::Edit(edit) = req.clone();
            r.host_edit(edit, cx);
        });
        Self {
            book: HostBook::from_cache(cache),
            started: false,
            directory,
            _sub: Some(sub),
        }
    }
}

impl Root {
    /// Na abertura: os remotos do cache entram na lateral (sem conectar).
    pub(super) fn fleet_init(&mut self, cx: &mut Context<Self>) {
        self.apply_plan(cx);
        self.sync_directory(cx);
    }

    /// Chamado a cada desenho: no primeiro, agenda a conexão dos remotos
    /// para depois do quadro.
    pub(super) fn fleet_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fleet.started {
            return;
        }
        self.fleet.started = true;
        cx.on_next_frame(window, |r, _, cx| r.start_remotes(cx));
    }

    fn start_remotes(&mut self, cx: &mut Context<Self>) {
        let idle: Vec<String> = self
            .hosts
            .iter()
            .filter(|h| h.as_remote().is_some() && h.connect.is_none() && h.control.is_none())
            .map(|h| h.id.clone())
            .collect();
        for id in idle {
            self.connect_host(&id, None, cx);
        }
    }

    /// Muda o estado do host na lateral e na tela Hosts.
    pub(super) fn set_host_status(&mut self, id: &str, status: HostStatus, cx: &mut Context<Self>) {
        self.ws.set_status(id, status);
        self.sync_directory(cx);
        cx.notify();
    }

    /// "Tentar de novo" do host fora do ar: larga a espera da próxima
    /// tentativa e disca agora. Conectado, nada.
    pub(super) fn retry_host(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        if self.hosts[i].control.is_some() {
            return;
        }
        self.hosts[i].connect = None;
        self.set_host_status(id, HostStatus::Connecting, cx);
        self.connect_host(id, None, cx);
    }

    /// Conecta um remoto pelo primeiro endereço que responder; falhou,
    /// mostra por quê e tenta de novo com espera crescente.
    pub(super) fn dial_remote(&mut self, id: &str, token: Option<String>, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        let Dial::Remote { remote, last_good } = &self.hosts[i].dial else {
            return;
        };
        let urls = ordered(&candidates(&remote.endpoints), last_good.as_deref());
        let tunnel = ssh::target(&remote.endpoints).map(|t| (t, ssh::local_socket(id)));
        let id = id.to_owned();
        if token.is_none() {
            self.set_host_status(&id, HostStatus::Connecting, cx);
        }
        self.hosts[i].connect = Some(cx.spawn(async move |this, cx| {
            let mut retry = Retry::default();
            let mut token = token;
            loop {
                match connect_remote(urls.clone(), tunnel.clone(), token.take()).await {
                    Ok(done) => {
                        let _ = this.update(cx, |r, cx| r.remote_connected(&id, done, cx));
                        return;
                    }
                    Err(problem) => {
                        tracing::warn!(host = %id, problem = %problem.human(), "remoto sem conexão");
                        let (status, wait) = retry.failed(&problem);
                        if this
                            .update(cx, |r, cx| r.set_host_status(&id, status, cx))
                            .is_err()
                        {
                            return;
                        }
                        cx.background_executor().timer(wait).await;
                    }
                }
            }
        }));
    }

    fn remote_connected(&mut self, id: &str, done: Connected, cx: &mut Context<Self>) {
        let Some(i) = self.host_index(id) else { return };
        if let Dial::Remote { last_good, .. } = &mut self.hosts[i].dial {
            *last_good = Some(done.url);
        }
        self.hosts[i].tunnel = done.tunnel;
        self.host_connected(id, done.control, cx);
    }

    /// Evento do Rex local: `hosts_changed` com hash novo relê a lista.
    pub(super) fn maybe_hosts_changed(
        &mut self,
        event: &exodus_proto::Event,
        cx: &mut Context<Self>,
    ) {
        if let exodus_proto::Event::Unknown { name, raw } = event
            && name == HOSTS_CHANGED
            && self.fleet.book.needs_list(raw)
        {
            self.refresh_hosts(cx);
        }
    }

    /// `server.status` (quem é esta máquina) e `hosts.list` no Rex local.
    pub(super) fn refresh_hosts(&mut self, cx: &mut Context<Self>) {
        let Some(control) = self.control(LOCAL_HOST) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let me = book::server_host_id(&control).await;
            let list = book::list(&control).await;
            let _ = this.update(cx, |r, cx| {
                r.fleet.book.set_local_id(me);
                match list {
                    Ok(list) => {
                        r.fleet.book.apply_list(list);
                    }
                    Err(e) => tracing::warn!(error = %e, "hosts.list falhou"),
                }
                r.hosts_updated(cx);
            });
        })
        .detach();
    }

    /// A lista mudou: grava o cache, ajusta as conexões e as telas.
    fn hosts_updated(&mut self, cx: &mut Context<Self>) {
        let mut cache = self.fleet.book.cache().clone();
        // O nome desta máquina não vem do Rex: fica o do config.
        cache
            .this_machine_label
            .clone_from(&self.config.hosts.this_machine_label);
        if self.live.read(cx).config().hosts != cache {
            self.live
                .update(cx, |l, cx| l.edit(|c| c.hosts = cache, cx));
        }
        self.apply_plan(cx);
        let (sync, diags) = (
            self.fleet.book.sync().clone(),
            self.fleet.book.diagnostics().to_vec(),
        );
        self.fleet
            .directory
            .update(cx, |d, cx| d.set_list(sync, diags, cx));
        self.sync_directory(cx);
        self.model_changed(cx);
    }

    /// Cria, reendereça, renomeia e tira conexões para seguir a lista.
    fn apply_plan(&mut self, cx: &mut Context<Self>) {
        let current: Vec<Remote> = self
            .hosts
            .iter()
            .filter_map(|h| h.as_remote().cloned())
            .collect();
        for change in plan(&current, &self.fleet.book.remotes()) {
            self.apply_change(change, cx);
        }
    }

    fn apply_change(&mut self, change: Change, cx: &mut Context<Self>) {
        match change {
            Change::Add(remote) => {
                let id = remote.id.clone();
                self.ws.add_host(&id, &remote.label);
                self.hosts.push(HostConn::remote(remote));
                if self.fleet.started {
                    self.connect_host(&id, None, cx);
                }
            }
            Change::Readdress(remote) => {
                let id = remote.id.clone();
                let Some(i) = self.host_index(&id) else {
                    return;
                };
                self.ws.rename_host(&id, &remote.label);
                self.hosts[i].drop_link();
                for (_, view) in self.terminals(&id) {
                    view.update(cx, |v, cx| v.hub_lost(cx));
                }
                self.hosts[i].dial = Dial::Remote {
                    remote,
                    last_good: None,
                };
                if self.fleet.started {
                    self.connect_host(&id, None, cx);
                }
            }
            Change::Rename { id, label } => {
                self.ws.rename_host(&id, &label);
                if let Some(i) = self.host_index(&id)
                    && let Dial::Remote { remote, .. } = &mut self.hosts[i].dial
                {
                    remote.label = label;
                }
            }
            Change::Remove(id) => {
                tracing::info!(host = %id, "host saiu da lista");
                self.hosts.retain(|h| h.id != id);
                self.ws.remove_host(&id);
            }
        }
    }

    /// Uma edição da tela Hosts, mandada ao Rex local.
    fn host_edit(&mut self, edit: HostEdit, cx: &mut Context<Self>) {
        let dir = self.fleet.directory.clone();
        let Some(control) = self.control(LOCAL_HOST) else {
            let why = t!("host.local_down").to_owned();
            dir.update(cx, |d, cx| d.finished(Err(why), cx));
            return;
        };
        let fut = book::send_edit(control, self.fleet.book.sync().clone(), edit);
        cx.spawn(async move |this, cx| {
            let done = fut.await;
            let _ = this.update(cx, |r, cx| {
                let result = r.fleet.book.finish(done);
                r.hosts_updated(cx);
                dir.update(cx, |d, cx| d.finished(result, cx));
            });
        })
        .detach();
    }

    /// `[hosts]` mudou: o nome desta máquina vale já na lateral, na
    /// busca e na tela Hosts.
    pub(super) fn rename_local(&mut self, cx: &mut Context<Self>) {
        let label = super::local_label(&self.config);
        if self.ws.host(LOCAL_HOST).is_some_and(|h| h.label != label) {
            self.ws.rename_host(LOCAL_HOST, &label);
            self.sync_directory(cx);
        }
    }

    /// Linhas da tela Hosts, na ordem da lateral.
    fn sync_directory(&mut self, cx: &mut Context<Self>) {
        let lines: Vec<HostLine> = self.ws.hosts.iter().map(|h| self.line(h)).collect();
        self.fleet
            .directory
            .update(cx, |d, cx| d.set_lines(lines, cx));
    }

    fn line(&self, h: &crate::workspace::Host) -> HostLine {
        let declared = self
            .fleet
            .book
            .sync()
            .hosts()
            .iter()
            .any(|x| x.id == h.id && x.is_declared());
        let kind = match (h.id == LOCAL_HOST, declared) {
            (true, _) => LineKind::Local,
            (false, true) => LineKind::Declared,
            (false, false) => LineKind::Remote,
        };
        let (status, tone) = status_text(&h.status);
        HostLine {
            id: h.id.clone(),
            label: h.label.clone(),
            address: self
                .hosts
                .iter()
                .find(|c| c.id == h.id)
                .map(HostConn::address)
                .unwrap_or_default(),
            status,
            tone,
            kind,
        }
    }
}

/// Texto e cor do estado da conexão.
#[must_use]
pub fn status_text(status: &HostStatus) -> (String, Tone) {
    match status {
        HostStatus::Connecting => (t!("status.connecting").to_owned(), Tone::Waiting),
        HostStatus::Online => (t!("status.connected").to_owned(), Tone::Good),
        HostStatus::Offline(why) => (why.clone(), Tone::Waiting),
        HostStatus::Error(why) => (why.clone(), Tone::Bad),
    }
}
