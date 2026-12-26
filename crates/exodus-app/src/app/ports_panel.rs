//! A casca do app Portas: monta as linhas (túneis do host e portas dos
//! terminais), relê os túneis de cada sessão remota enquanto o app está
//! na tela ([`TICK`]; as conexões mudam sem evento) e faz o que a vista
//! pede.
//!
//! Os túneis vêm do host (`session.list_blocks` + `tunnel.info`): a lista
//! mostra também os do `rex forward` e de outros clients, e o × fecha
//! qualquer um. Eles são relidos também com o app fechado quando um bloco
//! nasce ou fecha: o túnel de outro client **nesta máquina** (o `rex
//! forward` de um script, com a porta local ocupada aqui) é reusado em vez
//! de abrir outro, e a porta dele não gera aviso.

use std::collections::HashMap;
use std::time::Duration;

use exodus_proto::{BlockId, SessionId, TunnelInfo};
use gpui::{Context, Task};

use super::Root;
use crate::ports_view::{PortRow, PortTarget, PortsEvent};

/// De quanto em quanto a lista relê os túneis com o app na tela.
const TICK: Duration = Duration::from_secs(3);

/// Um túnel lido do host.
pub(super) struct Listed {
    host: String,
    session: SessionId,
    block: BlockId,
    info: TunnelInfo,
}

/// O estado da leitura dos túneis.
#[derive(Default)]
pub(super) struct PanelPorts {
    listed: Vec<Listed>,
    /// Túneis de outros clients que escutam nesta máquina: (host, sessão,
    /// porta no host) → porta aqui.
    foreign: HashMap<(String, SessionId, u16), u16>,
    /// Lendo agora; `again` = pediram de novo no meio.
    fetching: bool,
    again: bool,
    /// O relógio enquanto o app está na tela.
    ticker: Option<Task<()>>,
}

impl Root {
    /// O app Portas apareceu ou sumiu: liga ou desliga o relógio.
    pub(super) fn sync_ports_panel(&mut self, shown: bool, cx: &mut Context<Self>) {
        if shown == self.ports_panel.ticker.is_some() {
            if shown {
                self.push_port_rows(cx);
            }
            return;
        }
        if !shown {
            self.ports_panel.ticker = None;
            return;
        }
        self.ports_panel.ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                let alive = this.update(cx, |r, cx| r.refresh_port_rows(cx));
                if alive.is_err() {
                    return;
                }
                cx.background_executor().timer(TICK).await;
            }
        }));
    }

    /// Relê os túneis das sessões remotas.
    pub(super) fn refresh_port_rows(&mut self, cx: &mut Context<Self>) {
        self.push_port_rows(cx);
        if self.ports_panel.fetching {
            self.ports_panel.again = true;
            return;
        }
        self.ports_panel.fetching = true;
        let jobs: Vec<_> = self
            .ws
            .hosts
            .iter()
            .filter(|h| !self.host_is_local(&h.id))
            .filter_map(|h| Some((h, self.control(&h.id)?)))
            .flat_map(|(h, c)| {
                h.sessions
                    .iter()
                    .map(move |s| (h.id.clone(), s.id.clone(), c.clone()))
            })
            .collect();
        cx.spawn(async move |this, cx| {
            let mut out = Vec::new();
            for (host, session, control) in jobs {
                let Ok(blocks) = control.list_blocks(&session).await else {
                    continue;
                };
                for b in blocks.into_iter().filter(|b| b.is_dial_tunnel()) {
                    if let Ok(info) = control.tunnel_info(&session, &b.block_id).await {
                        out.push(Listed {
                            host: host.clone(),
                            session: session.clone(),
                            block: b.block_id,
                            info,
                        });
                    }
                }
            }
            let _ = this.update(cx, |r, cx| {
                r.ports_panel.listed = out;
                r.ports_panel.foreign = r.foreign_tunnels();
                r.ports_panel.fetching = false;
                r.push_port_rows(cx);
                if std::mem::take(&mut r.ports_panel.again) {
                    r.refresh_port_rows(cx);
                }
            });
        })
        .detach();
    }

    /// Os túneis de outros clients cuja porta local está ocupada aqui.
    fn foreign_tunnels(&self) -> HashMap<(String, SessionId, u16), u16> {
        let ours = |b: &BlockId| self.ports.ours.iter().any(|t| t.forward.block() == b);
        self.ports_panel
            .listed
            .iter()
            .filter(|l| !ours(&l.block))
            .filter_map(|l| {
                let (remote, local) = (l.info.target_port()?, l.info.local_port()?);
                let here = !exodus_core::ports::port_free(local);
                here.then(|| ((l.host.clone(), l.session.clone(), remote), local))
            })
            .collect()
    }

    /// A porta aqui de um túnel que já leva à porta `remote` da sessão
    /// (deste app ou de outro client nesta máquina).
    pub(super) fn tunnel_here(&self, host: &str, session: &SessionId, remote: u16) -> Option<u16> {
        if let Some(t) = self.ports.ours_for(host, session, remote) {
            return Some(t.local);
        }
        let key = (host.to_owned(), session.clone(), remote);
        self.ports_panel.foreign.get(&key).copied()
    }

    /// Manda as linhas e a sessão do formulário à vista.
    fn push_port_rows(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self
            .panel
            .view
            .as_ref()
            .and_then(|p| p.read(cx).ports().cloned())
        else {
            return;
        };
        let rows = self.port_rows();
        let target = self.port_target();
        view.update(cx, |v, cx| v.set_rows(rows, target, cx));
    }

    fn port_rows(&self) -> Vec<PortRow> {
        let mut rows: Vec<PortRow> = Vec::new();
        for l in &self.ports_panel.listed {
            let Some(remote) = l.info.target_port() else {
                continue;
            };
            rows.push(PortRow {
                host: l.host.clone(),
                session: l.session.clone(),
                place: self.port_place(&l.host, &l.session),
                remote,
                local: l.info.local_port(),
                program: self.port_program(&l.host, &l.session, remote),
                connections: l.info.connections,
                tunnel: Some(l.block.clone()),
            });
        }
        for t in &self.ports.ours {
            if !rows
                .iter()
                .any(|r| r.tunnel.as_ref() == Some(t.forward.block()))
            {
                rows.push(PortRow {
                    host: t.host.clone(),
                    session: t.session.clone(),
                    place: self.port_place(&t.host, &t.session),
                    remote: t.remote,
                    local: Some(t.local),
                    program: self.port_program(&t.host, &t.session, t.remote),
                    connections: t.forward.connections() as u64,
                    tunnel: Some(t.forward.block().clone()),
                });
            }
        }
        self.detected_rows(&mut rows);
        rows.sort_by(|a, b| (&a.place, a.remote).cmp(&(&b.place, b.remote)));
        rows
    }

    /// As portas dos terminais que ainda não têm túnel.
    fn detected_rows(&self, rows: &mut Vec<PortRow>) {
        for (host, watch) in &self.ports.watch {
            for ((session, _), ports) in watch.all() {
                for port in ports {
                    let has = rows
                        .iter()
                        .any(|r| r.host == *host && r.session == *session && r.remote == *port);
                    if !has {
                        rows.push(PortRow {
                            host: host.clone(),
                            session: session.clone(),
                            place: self.port_place(host, session),
                            remote: *port,
                            local: None,
                            program: self.port_program(host, session, *port),
                            connections: 0,
                            tunnel: None,
                        });
                    }
                }
            }
        }
    }

    fn port_place(&self, host: &str, session: &SessionId) -> String {
        format!(
            "{} › {}", // no-i18n: separador
            self.port_host_name(host),
            self.port_session_name(host, session)
        )
    }

    /// O programa de algum terminal da sessão que ouve a porta.
    fn port_program(&self, host: &str, session: &SessionId, port: u16) -> Option<String> {
        let watch = self.ports.watch.get(host)?;
        watch
            .all()
            .filter(|((s, _), ports)| s == session && ports.contains(&port))
            .find_map(|((_, b), _)| {
                let key = (host.to_owned(), b.clone(), port);
                self.ports.holders.get(&key).cloned()
            })
    }

    /// A sessão do terminal na tela, se é de host remoto.
    fn port_target(&self) -> Option<PortTarget> {
        let key = self.active.as_ref().filter(|k| !k.is_local())?;
        if self.host_is_local(&key.host) {
            return None;
        }
        Some(PortTarget {
            host: key.host.clone(),
            session: key.session.clone(),
            place: self.port_place(&key.host, &key.session),
        })
    }

    /// O que o app Portas pediu.
    pub(super) fn on_ports_event(&mut self, e: &PortsEvent, cx: &mut Context<Self>) {
        match e {
            PortsEvent::Open {
                host,
                session,
                remote,
                sub,
            } => self.open_port(host, session, *remote, sub.clone(), true, cx),
            PortsEvent::Close {
                host,
                session,
                block,
            } => self.close_tunnel(host, session, block, cx),
        }
    }
}
