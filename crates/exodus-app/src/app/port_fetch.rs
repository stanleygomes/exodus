//! A leitura dos túneis dos hosts remotos (`session.list_blocks`,
//! `tunnel.info` e `session.list_clients`), para reconhecer os túneis de
//! outros clients **nesta máquina**.
//!
//! Relê quando um bloco nasce ou fecha num host remoto e quando uma porta
//! muda: o túnel do `rex forward` de um script
//! (dono do bloco com o rótulo desta máquina e porta local ocupada aqui) é
//! reusado em vez de abrir outro, e a porta dele não gera aviso.
//!
//! - Pedidos colados viram uma leitura só ([`SETTLE`]) e no máximo uma
//!   espera atrás da que está no ar.
//! - Cada chamada tem prazo ([`CALL_WAIT`]): um host que não responde é
//!   largado naquela leitura, sem segurar os outros.

use std::collections::HashMap;
use std::future::Future;
use std::time::Duration;

use exodus_proto::{BlockId, Control, SessionId, TunnelInfo};
use gpui::{AppContext as _, AsyncApp, Context};

use super::Root;

/// Espera antes de ler, para juntar os pedidos de uma rajada.
const SETTLE: Duration = Duration::from_millis(300);
/// Prazo de cada chamada ao host.
const CALL_WAIT: Duration = Duration::from_secs(3);

/// Um túnel lido do host.
struct Listed {
    host: String,
    session: SessionId,
    block: BlockId,
    info: TunnelInfo,
    /// O rótulo do client que carrega o túnel (o `rex` põe o nome da
    /// máquina).
    owner: Option<String>,
}

/// Os túneis lidos dos hosts.
#[derive(Default)]
pub(super) struct Tunnels {
    listed: Vec<Listed>,
    /// Túneis de outros clients que escutam nesta máquina: (host, sessão,
    /// porta no host) → porta aqui.
    foreign: HashMap<(String, SessionId, u16), u16>,
    /// Lendo agora; `again` = pediram de novo no meio.
    fetching: bool,
    again: bool,
}

impl Root {
    /// A porta aqui de um túnel que já leva à porta `remote` da sessão
    /// (deste app ou de outro client nesta máquina).
    pub(super) fn tunnel_here(&self, host: &str, session: &SessionId, remote: u16) -> Option<u16> {
        if let Some(t) = self.ports.ours_for(host, session, remote) {
            return Some(t.local);
        }
        let key = (host.to_owned(), session.clone(), remote);
        self.tunnels.foreign.get(&key).copied()
    }

    /// Relê os túneis das sessões remotas.
    pub(super) fn refresh_tunnels(&mut self, cx: &mut Context<Self>) {
        if self.tunnels.fetching {
            self.tunnels.again = true;
            return;
        }
        self.tunnels.fetching = true;
        let jobs = self.tunnel_jobs();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let mut out = Vec::new();
            for (host, sessions, control) in jobs {
                if read_host(&host, &sessions, &control, cx, &mut out)
                    .await
                    .is_none()
                {
                    tracing::debug!(%host, "túneis do host não vieram a tempo");
                }
            }
            let _ = this.update(cx, |r, cx| {
                r.tunnels.listed = out;
                r.tunnels.foreign = r.foreign_tunnels();
                r.tunnels.fetching = false;
                cx.notify();
                if std::mem::take(&mut r.tunnels.again) {
                    r.refresh_tunnels(cx);
                }
            });
        })
        .detach();
    }

    /// As sessões de cada host remoto conectado.
    fn tunnel_jobs(&self) -> Vec<(String, Vec<SessionId>, Control)> {
        self.ws
            .hosts
            .iter()
            .filter(|h| !self.host_is_local(&h.id))
            .filter_map(|h| {
                let sessions = h.sessions.iter().map(|s| s.id.clone()).collect();
                Some((h.id.clone(), sessions, self.control(&h.id)?))
            })
            .collect()
    }

    /// Os túneis de outros clients desta máquina: o dono tem o rótulo dela
    /// e a porta local está ocupada aqui.
    fn foreign_tunnels(&self) -> HashMap<(String, SessionId, u16), u16> {
        let Some(me) = machine_name() else {
            return HashMap::new();
        };
        let ours = |b: &BlockId| self.ports.ours.iter().any(|t| t.forward.block() == b);
        self.tunnels
            .listed
            .iter()
            .filter(|l| !ours(&l.block) && l.owner.as_deref() == Some(me.as_str()))
            .filter_map(|l| {
                let (remote, local) = (l.info.target_port()?, l.info.local_port()?);
                let here = !exodus_core::ports::port_free(local);
                here.then(|| ((l.host.clone(), l.session.clone(), remote), local))
            })
            .collect()
    }
}

/// Lê os túneis das sessões de um host; `None` se uma chamada estourou o
/// prazo (o resto do host fica para a próxima).
async fn read_host(
    host: &str,
    sessions: &[SessionId],
    control: &Control,
    cx: &mut AsyncApp,
    out: &mut Vec<Listed>,
) -> Option<()> {
    for session in sessions {
        let Ok(blocks) = within(cx, control.list_blocks(session)).await? else {
            continue;
        };
        let tunnels: Vec<_> = blocks.into_iter().filter(|b| b.is_dial_tunnel()).collect();
        if tunnels.is_empty() {
            continue;
        }
        let clients = within(cx, control.list_clients(session))
            .await?
            .unwrap_or_default();
        for b in tunnels {
            let Ok(info) = within(cx, control.tunnel_info(session, &b.block_id)).await? else {
                continue;
            };
            let owner = clients
                .iter()
                .find(|c| c.client_id.is_some() && c.client_id == info.last_owner)
                .map(|c| c.info.label.clone());
            out.push(Listed {
                host: host.to_owned(),
                session: session.clone(),
                block: b.block_id,
                info,
                owner,
            });
        }
    }
    Some(())
}

/// O resultado de `fut`, ou `None` se passar de [`CALL_WAIT`].
async fn within<T: Send + 'static>(
    cx: &mut AsyncApp,
    fut: impl Future<Output = T> + Send + 'static,
) -> Option<T> {
    let (tx, rx) = async_channel::bounded(1);
    let done = tx.clone();
    let executor = cx.background_executor().clone();
    let timer = executor.timer(CALL_WAIT);
    cx.background_spawn(async move {
        let _ = done.send(Some(fut.await)).await;
    })
    .detach();
    cx.background_spawn(async move {
        timer.await;
        let _ = tx.send(None).await;
    })
    .detach();
    rx.recv().await.ok().flatten()
}

/// O nome desta máquina, como o `rex` o põe no rótulo do client.
fn machine_name() -> Option<String> {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}
