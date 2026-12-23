//! Várias máquinas contra dois rex servers isolados (nunca o do dono): um
//! é o principal (socket unix, dono da lista de hosts), o outro é o
//! remoto, alcançado por HTTPS pelo proxy TLS de teste do `exodus-proto`
//! (CA descartável). Mesmo código sem GPUI que a casca usa (`fleet`,
//! `workspace`, `net`): o app vê as sessões dos dois, um `hosts.put` de
//! outro client aparece, a edição com conflito relê e reaplica, e a queda
//! do remoto mostra o problema e reconecta.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, missing_docs)]

use crate::support;
#[allow(dead_code)]
#[path = "../../exodus-proto/tests/support/tls_proxy.rs"]
mod tls_proxy;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use exodus_app::connection;
use exodus_app::fleet::book::{self, HOSTS_CHANGED, send_edit};
use exodus_app::fleet::{Change, HostBook, Problem, Retry, candidates, connect_first, plan};
use exodus_app::workspace::net;
use exodus_app::workspace::{Effect, HostStatus, Workspace};
use exodus_core::hosts::{Host, HostEdit, HostSync};
use exodus_proto::{Control, ControlEvent, Endpoint, Event, EventScope, shell_layout};
use serde_json::json;
use support::{RexServer, TIMEOUT, block_on};
use tls_proxy::{TlsProxy, Upstream};

const LOCAL: &str = "local";

/// A casca sem janela: o modelo, a lista e um control por host.
struct Shell {
    ws: Workspace,
    book: HostBook,
    controls: HashMap<String, Control>,
    /// URLs que funcionaram (o `last_good` da casca).
    urls: HashMap<String, String>,
    ca: Vec<u8>,
}

impl Shell {
    fn open(primary: &RexServer, ca: Vec<u8>) -> Self {
        let mut shell = Self {
            ws: Workspace::new(),
            book: HostBook::default(),
            controls: HashMap::new(),
            urls: HashMap::new(),
            ca,
        };
        let control = block_on(connection::connect(primary.endpoint.clone(), None)).unwrap();
        shell.ws.add_host(LOCAL, "esta");
        shell.online(LOCAL, control);
        shell.refresh();
        shell
    }

    fn online(&mut self, host: &str, control: Control) {
        self.ws.set_status(host, HostStatus::Online);
        self.controls.insert(host.to_owned(), control);
        self.resync(host);
    }

    fn resync(&mut self, host: &str) {
        let control = self.controls[host].clone();
        let list = block_on(control.attach_all(EventScope::All)).unwrap();
        let fx = self.ws.set_sessions(host, &list);
        self.run(fx);
    }

    fn run(&mut self, mut queue: Vec<Effect>) {
        while let Some(effect) = queue.pop() {
            let host = match &effect {
                Effect::Attach { host, .. }
                | Effect::FetchView { host, .. }
                | Effect::FetchInfo { host, .. }
                | Effect::ListDir { host, .. } => host.clone(),
            };
            let Some(control) = self.controls.get(&host).cloned() else {
                continue;
            };
            let outcome = block_on(net::request(&control, effect));
            queue.extend(self.ws.apply_outcome(outcome));
        }
    }

    /// `server.status` + `hosts.list` no principal e o plano de conexões.
    fn refresh(&mut self) {
        let local = self.controls[LOCAL].clone();
        self.book
            .set_local_id(block_on(book::server_host_id(&local)));
        self.book.apply_list(block_on(book::list(&local)).unwrap());
        let current: Vec<_> = self
            .ws
            .hosts
            .iter()
            .filter(|h| h.id != LOCAL)
            .map(|h| exodus_app::fleet::Remote {
                id: h.id.clone(),
                label: h.label.clone(),
                endpoints: self.endpoints_of(&h.id),
            })
            .collect();
        for change in plan(&current, &self.book.remotes()) {
            match change {
                Change::Add(r) => {
                    self.ws.add_host(&r.id, &r.label);
                    let _ = self.dial(&r.id);
                }
                Change::Rename { id, label } => self.ws.rename_host(&id, &label),
                Change::Remove(id) => {
                    self.controls.remove(&id);
                    self.ws.remove_host(&id);
                }
                Change::Readdress(r) => {
                    let _ = self.dial(&r.id);
                }
            }
        }
    }

    fn endpoints_of(&self, id: &str) -> Vec<String> {
        let hosts = self.book.sync().hosts();
        hosts
            .iter()
            .find(|h| h.id == id)
            .map(|h| h.endpoints.clone())
            .unwrap_or_default()
    }

    /// Conecta o remoto como a casca: candidatos em ordem, problema no
    /// cabeçalho, nova tentativa (aqui sem esperar).
    fn dial(&mut self, id: &str) -> Option<Problem> {
        let urls = candidates(&self.endpoints_of(id));
        let token = self
            .controls
            .get(id)
            .and_then(|c| c.reconnect_token().map(str::to_owned));
        match block_on(connect_first(urls, Some(self.ca.clone()), token)) {
            Ok(done) => {
                self.urls.insert(id.to_owned(), done.url);
                self.online(id, done.control);
                None
            }
            Err(problem) => {
                let (status, _) = Retry::default().failed(&problem);
                self.ws.set_status(id, status);
                self.controls.remove(id);
                Some(problem)
            }
        }
    }

    /// Aplica eventos de todos os hosts até `cond` valer.
    fn until(&mut self, what: &str, cond: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while !cond(self) {
            assert!(Instant::now() < deadline, "tempo esgotado: {what}");
            let mut idle = true;
            let hosts: Vec<String> = self.controls.keys().cloned().collect();
            for host in hosts {
                let Some(rx) = self.controls.get(&host).map(Control::events) else {
                    continue;
                };
                if let Ok(event) = rx.try_recv() {
                    idle = false;
                    self.on_event(&host, event);
                }
            }
            if idle {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    fn on_event(&mut self, host: &str, event: ControlEvent) {
        match event {
            ControlEvent::Event(msg) => {
                if let Event::Unknown { name, raw } = &msg.event
                    && name == HOSTS_CHANGED
                    && host == LOCAL
                {
                    if self.book.needs_list(raw) {
                        self.refresh();
                    }
                    return;
                }
                let fx = self.ws.apply_event(host, &msg.event);
                self.run(fx);
            }
            ControlEvent::Gap(_) | ControlEvent::Overflow { .. } => self.resync(host),
            ControlEvent::Closed(_) => {
                self.ws
                    .set_status(host, HostStatus::Offline("reconectando…".into()));
                let _ = self.dial(host);
            }
        }
    }

    fn sessions(&self, host: &str) -> Vec<String> {
        self.ws.host(host).map_or_else(Vec::new, |h| {
            h.sessions.iter().map(|s| s.label.clone()).collect()
        })
    }

    fn remote_id(&self, label: &str) -> Option<String> {
        let h = self.ws.hosts.iter().find(|h| h.label == label)?;
        Some(h.id.clone())
    }
}

fn sh() -> serde_json::Value {
    shell_layout(Some(json!({ "shell": "/bin/sh", "login": false })))
}

fn unix_path(server: &RexServer) -> std::path::PathBuf {
    match &server.endpoint {
        Endpoint::Unix(p) => p.clone(),
        other => panic!("server isolado sem socket: {other:?}"),
    }
}

fn put(control: &Control, label: &str, endpoints: &[&str]) {
    let host = Host {
        label: label.into(),
        endpoints: endpoints.iter().map(|e| (*e).to_owned()).collect(),
        ..Host::default()
    };
    let op = HostSync::default().put(host).unwrap();
    let _: serde_json::Value = block_on(control.call(op.method(), op.payload().unwrap())).unwrap();
}

#[test]
fn dois_hosts_lista_sincronizada_conflito_e_queda_do_remoto() {
    let primary = RexServer::start();
    let remote = RexServer::start();
    let proxy = TlsProxy::start(Upstream::Unix(unix_path(&remote)));
    let other = block_on(connection::connect(primary.endpoint.clone(), None)).unwrap();
    block_on(other.create_session("casa", vec![sh()])).unwrap();
    let far = block_on(connection::connect(remote.endpoint.clone(), None)).unwrap();
    block_on(far.create_session("remota", vec![sh()])).unwrap();

    let mut shell = Shell::open(&primary, proxy.ca_der.clone());
    assert_eq!(shell.sessions(LOCAL), ["casa"]);

    // Outro client (o iPhone) adiciona o remoto: o primeiro endereço não
    // responde, o segundo (o proxy TLS) sim.
    let addr = proxy.url.trim_start_matches("https://").to_owned();
    put(&other, "studio", &["127.0.0.1:1", &addr]);
    shell.until("remoto aparece com as sessões dele", |s| {
        s.remote_id("studio")
            .is_some_and(|id| s.sessions(&id) == ["remota"])
    });
    let id = shell.remote_id("studio").unwrap();
    assert_eq!(shell.urls[&id], proxy.url, "vale o primeiro que responde");
    assert_eq!(shell.ws.host(&id).unwrap().status, HostStatus::Online);

    // Renomear daqui; outro client pega o nome "lab" antes (cache velho):
    // o server responde conflito, a lista é relida e o erro é humano.
    let stale = shell.book.sync().clone();
    let edit = HostEdit::Rename {
        id: id.clone(),
        label: "lab".into(),
    };
    put(&other, "lab", &["lab.example.ts.net"]);
    let done = block_on(send_edit(shell.controls[LOCAL].clone(), stale, edit));
    assert!(done.relisted.is_some(), "conflito relê a lista");
    assert_eq!(
        shell.book.finish(done),
        Err(exodus_app::t!("host.error.label_taken").into())
    );
    let edit = HostEdit::Rename {
        id: id.clone(),
        label: "oficina".into(),
    };
    let done = block_on(send_edit(
        shell.controls[LOCAL].clone(),
        shell.book.sync().clone(),
        edit,
    ));
    shell.book.finish(done).unwrap();
    shell.until("nome novo chega pelo hosts_changed", |s| {
        s.ws.host(&id).is_some_and(|h| h.label == "oficina")
    });

    // Queda do remoto: o control cai, o cabeçalho mostra e ele reconecta.
    let before = proxy.accepted();
    proxy.cut(0);
    shell.until("remoto reconectado", |s| {
        proxy.accepted() > before
            && s.ws
                .host(&id)
                .is_some_and(|h| h.status == HostStatus::Online)
            && s.sessions(&id) == ["remota"]
    });

    // Remover pela tela Hosts tira o host da lateral.
    let op = HostEdit::Remove(id.clone());
    let done = block_on(send_edit(
        shell.controls[LOCAL].clone(),
        shell.book.sync().clone(),
        op,
    ));
    shell.book.finish(done).unwrap();
    shell.until("host removido some", |s| s.ws.host(&id).is_none());
}

#[test]
fn remoto_recusando_ou_fora_do_ar_mostra_o_porque() {
    let forbidden = TlsProxy::start(Upstream::Respond(
        "HTTP/1.1 403 Forbidden\r\ncontent-type: application/json\r\n\
         content-length: 26\r\nconnection: close\r\n\r\n{\"error\":\"not the owner\"}\n",
    ));
    let urls = vec![forbidden.url.clone()];
    let got = block_on(connect_first(urls, Some(forbidden.ca_der.clone()), None));
    let problem = got.err().unwrap();
    assert_eq!(problem, Problem::Unauthorized);
    let (status, wait) = Retry::default().failed(&problem);
    assert_eq!(
        status,
        HostStatus::Error(exodus_app::t!("host.problem.unauthorized").into())
    );
    assert_eq!(wait, Duration::from_secs(60));

    // Certificado de outra CA: "certificado inválido".
    let other_ca = TlsProxy::start(Upstream::Respond("HTTP/1.1 200 OK\r\n\r\n"));
    let urls = vec![forbidden.url.clone()];
    let got = block_on(connect_first(urls, Some(other_ca.ca_der.clone()), None));
    assert_eq!(
        got.err().unwrap().human(),
        exodus_app::t!("host.problem.certificate")
    );
}
