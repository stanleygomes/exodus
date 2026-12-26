//! Abrir uma porta do host remoto no navegador desta máquina (dono,
//! 2026-12-26).
//!
//! Escuta aqui na mesma porta do host ([`bind_near`]; ocupada, a próxima
//! livre), cria o bloco de túnel na sessão (`session.new_block`, como o
//! `rex forward new -L`), passa as conexões por ele ([`Forward`]) e abre
//! o navegador em `localhost:<porta>`. Só avisa se não deu.
//!
//! Quem fechou o nosso túnel por fora (outro client, o CLI) também para o
//! [`Forward`] daqui ([`Root::tunnel_block_closed`]).

use exodus_core::ports::{Bound, bind_near, browser_url};
use exodus_proto::{BlockId, Control, Forward, SessionId};
use gpui::{AppContext as _, Context};

use super::Root;
use super::ports::OurTunnel;

/// Quanto esperar o host fechar cada túnel quando o app sai.
const CLOSE_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// O que fazer quando o túnel ficar pronto.
struct Want {
    host: String,
    session: SessionId,
    remote: u16,
}

impl Root {
    /// Abre a porta `remote` da sessão no navegador (com o túnel que já
    /// existe, ou um novo).
    pub(super) fn open_port(
        &mut self,
        host: &str,
        session: &SessionId,
        remote: u16,
        cx: &mut Context<Self>,
    ) {
        if let Some(local) = self.tunnel_here(host, session, remote) {
            return cx.open_url(&browser_url(local, None));
        }
        let key = (host.to_owned(), session.clone(), remote);
        if !self.ports.opening.insert(key.clone()) {
            return;
        }
        let want = Want {
            host: host.to_owned(),
            session: session.clone(),
            remote,
        };
        let Some(control) = self.control(host) else {
            self.ports.opening.remove(&key);
            return self.notice_port_failed(remote, t!("ports.offline").to_owned(), cx);
        };
        let bound = match bind_near(remote) {
            Ok(b) => b,
            Err(e) => {
                self.ports.opening.remove(&key);
                return self.notice_port_failed(remote, e.to_string(), cx);
            }
        };
        let addr = format!("127.0.0.1:{}", bound.port);
        let fut = control.new_dial_tunnel(session, "localhost", remote, &addr);
        cx.spawn(async move |this, cx| {
            let block = fut.await;
            let _ = this.update(cx, |r, cx| {
                r.tunnel_created(want, bound, control, block, cx)
            });
        })
        .detach();
    }

    fn tunnel_created(
        &mut self,
        want: Want,
        bound: Bound,
        control: Control,
        block: exodus_proto::Result<BlockId>,
        cx: &mut Context<Self>,
    ) {
        let key = (want.host.clone(), want.session.clone(), want.remote);
        self.ports.opening.remove(&key);
        match start_forward(&want.session, bound.listener, &control, block, cx) {
            Ok(forward) => self.tunnel_ready(want, bound.port, forward, cx),
            Err(e) => {
                tracing::warn!(error = %e, port = want.remote, "túnel não abriu");
                self.notice_port_failed(want.remote, reason(&e), cx);
            }
        }
    }

    /// O túnel passou a escutar em `local`: guarda e abre o navegador.
    fn tunnel_ready(&mut self, want: Want, local: u16, forward: Forward, cx: &mut Context<Self>) {
        tracing::info!(remote = want.remote, local, "porta aberta aqui");
        self.ports.ours.push(OurTunnel {
            host: want.host.clone(),
            session: want.session.clone(),
            remote: want.remote,
            local,
            forward,
        });
        cx.open_url(&browser_url(local, None));
        self.refresh_tunnels(cx);
        cx.notify();
    }

    fn notice_port_failed(&mut self, port: u16, why: String, cx: &mut Context<Self>) {
        let title = t!("ports.failed", port = port);
        self.show_notice(title, why, cx);
    }

    /// Um bloco fechou no host: se era túnel nosso, para de escutar aqui.
    pub(super) fn tunnel_block_closed(
        &mut self,
        host: &str,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) {
        let before = self.ports.ours.len();
        self.ports
            .ours
            .retain(|t| t.host != host || t.forward.block() != block);
        if self.ports.ours.len() != before {
            tracing::info!(%block, "túnel fechado no host");
            cx.notify();
        }
        self.refresh_tunnels(cx);
    }

    /// Ao sair: fecha os túneis deste app no host (sem isso ficam órfãos
    /// na lista do `rex forward ls`). Todos de uma vez, com um prazo só.
    pub(super) fn close_our_tunnels(&mut self) {
        let closing: Vec<_> = std::mem::take(&mut self.ports.ours)
            .into_iter()
            .filter_map(|t| {
                std::thread::Builder::new()
                    .name("exodus-tunnel-close".into())
                    .spawn(move || t.forward.close(CLOSE_WAIT))
                    .map_err(|e| tracing::warn!(error = %e, "túnel não fechou ao sair"))
                    .ok()
            })
            .collect();
        for job in closing {
            if let Ok(Err(e)) = job.join() {
                tracing::warn!(error = %e, "túnel não fechou ao sair");
            }
        }
    }
}

/// O texto do erro para o aviso: recusa do server vai só com a mensagem
/// dele (sem código e status).
fn reason(e: &exodus_proto::Error) -> String {
    match e {
        exodus_proto::Error::Server(s) => s.message.clone(),
        other => other.to_string(),
    }
}

/// Passa a escutar pelo bloco criado; se não der, fecha o bloco (senão
/// ficaria órfão no host).
fn start_forward(
    session: &SessionId,
    listener: std::net::TcpListener,
    control: &Control,
    block: exodus_proto::Result<BlockId>,
    cx: &mut Context<Root>,
) -> exodus_proto::Result<Forward> {
    let block = block?;
    Forward::start(listener, control.clone(), session.clone(), block.clone()).inspect_err(|_| {
        let fut = control.close_block(session, &block);
        cx.background_spawn(fut).detach();
    })
}
