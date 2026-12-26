//! Portas dos terminais de host remoto (dono, 2026-12-26: o painel
//! "Ports" do VS Code Remote). O Rex conta as portas que os programas de
//! cada terminal ouvem (`terminal.ports` e o evento `ports_changed`); a
//! casca guarda a lista por terminal ([`Watch`]) para o chip do
//! cabeçalho e o app Portas, e avisa quando uma porta nova abre.
//!
//! - Ao aparecer, cada terminal de host remoto é lido uma vez: o que já
//!   estava aberto vai só para o chip, sem aviso.
//! - Host local não conta: a porta já está nesta máquina.
//! - Abrir e fechar túneis: `port_open.rs`. Chip: `port_chip.rs`. App
//!   Portas: `ports_panel.rs`.

use std::collections::{HashMap, HashSet};

use exodus_core::ports::Watch;
use exodus_proto::{BlockEvent, BlockId, Event, Forward, SessionEvent, SessionId, TerminalPorts};
use gpui::Context;

use super::Root;
use super::notice::NoticeButton;
use crate::workspace::TabKind;
use crate::workspace::dock::App;

/// Um terminal: sessão e bloco.
pub(super) type TermKey = (SessionId, BlockId);

/// Um túnel que este app carrega.
pub(super) struct OurTunnel {
    pub host: String,
    pub session: SessionId,
    /// Porta no host.
    pub remote: u16,
    /// Porta aqui.
    pub local: u16,
    pub forward: Forward,
}

/// Portas vistas e túneis abertos.
#[derive(Default)]
pub(super) struct PortsState {
    /// As portas de cada terminal, por host.
    pub watch: HashMap<String, Watch<TermKey>>,
    /// O programa que ouve cada porta (`node`, o script...).
    pub holders: HashMap<(String, BlockId, u16), String>,
    /// Terminais já lidos (ou com leitura a caminho).
    pub seeded: HashSet<(String, BlockId)>,
    /// Terminais com a leitura a caminho: o que chega antes dela não avisa.
    pending: HashSet<(String, BlockId)>,
    /// Os túneis deste app.
    pub ours: Vec<OurTunnel>,
    /// Túneis sendo criados (host, sessão, porta): sem pedir duas vezes.
    pub opening: HashSet<(String, SessionId, u16)>,
}

impl PortsState {
    /// O túnel deste app para a porta `remote` da sessão.
    pub fn ours_for(&self, host: &str, session: &SessionId, remote: u16) -> Option<&OurTunnel> {
        self.ours
            .iter()
            .find(|t| t.host == host && t.session == *session && t.remote == remote)
    }
}

impl Root {
    /// Os terminais (sessão e bloco) dos hosts remotos.
    fn remote_terminals(&self) -> Vec<(String, TermKey)> {
        let mut out = Vec::new();
        for host in self.ws.hosts.iter().filter(|h| !self.host_is_local(&h.id)) {
            for s in &host.sessions {
                let tabs = s.tabs.iter().filter(|t| t.kind == TabKind::Terminal);
                for pane in tabs.flat_map(|t| t.layout_panes()) {
                    if let Some(b) = &pane.block {
                        out.push((host.id.clone(), (s.id.clone(), b.clone())));
                    }
                }
            }
        }
        out
    }

    /// Lê as portas dos terminais remotos que apareceram e esquece os que
    /// saíram. Roda a cada mudança do modelo (só compara).
    pub(super) fn sync_ports(&mut self, cx: &mut Context<Self>) {
        let now = self.remote_terminals();
        let alive: HashSet<(String, BlockId)> = now
            .iter()
            .map(|(h, (_, b))| (h.clone(), b.clone()))
            .collect();
        self.ports.seeded.retain(|k| alive.contains(k));
        for (host, key) in now {
            if self.ports.seeded.insert((host.clone(), key.1.clone())) {
                self.seed_terminal(host, key, cx);
            }
        }
    }

    fn seed_terminal(&mut self, host: String, key: TermKey, cx: &mut Context<Self>) {
        let Some(control) = self.control(&host) else {
            self.ports.seeded.remove(&(host, key.1));
            return;
        };
        self.ports.pending.insert((host.clone(), key.1.clone()));
        let fut = control.terminal_ports(&key.0, &key.1);
        cx.spawn(async move |this, cx| {
            let ports = fut.await;
            let _ = this.update(cx, |r, cx| {
                let done = (host.clone(), key.1.clone());
                r.ports.pending.remove(&done);
                r.seeded(host, key, ports, cx);
            });
        })
        .detach();
    }

    /// A leitura inicial do terminal chegou.
    fn seeded(
        &mut self,
        host: String,
        key: TermKey,
        ports: exodus_proto::Result<TerminalPorts>,
        cx: &mut Context<Self>,
    ) {
        match ports {
            Ok(p) => {
                self.store_holders(&host, &key.1, &p);
                self.ports
                    .watch
                    .entry(host)
                    .or_default()
                    .seed(key, p.tcp_ports());
                cx.notify();
            }
            Err(e) => {
                tracing::debug!(error = %e, %host, "portas do terminal não vieram");
                // Lê de novo na próxima mudança do modelo.
                self.ports.seeded.remove(&(host, key.1));
            }
        }
    }

    fn store_holders(&mut self, host: &str, block: &BlockId, p: &TerminalPorts) {
        self.ports
            .holders
            .retain(|(h, b, _), _| h != host || b != block);
        for port in p.tcp_ports() {
            if let Some(h) = p.holder(port) {
                let key = (host.to_owned(), block.clone(), port);
                self.ports.holders.insert(key, short_holder(h));
            }
        }
    }

    /// Um evento do host que mexe com portas ou túneis.
    pub(super) fn ports_event(&mut self, host: &str, event: &Event, cx: &mut Context<Self>) {
        let (session_id, event) = match event {
            Event::Session { session_id, event } => (session_id, event),
            Event::SessionDestroyed { session_id } => {
                return self.ports_session_gone(host, session_id, cx);
            }
            _ => return,
        };
        match event {
            SessionEvent::Block {
                block_id,
                event: BlockEvent::PortsChanged(p),
                ..
            } if !self.host_is_local(host) => {
                self.ports_changed(host, session_id, block_id, p, cx);
            }
            SessionEvent::BlockClosed { block_id } => {
                if let Some(w) = self.ports.watch.get_mut(host) {
                    w.forget(&(session_id.clone(), block_id.clone()));
                }
                self.ports
                    .holders
                    .retain(|(h, b, _), _| h != host || b != block_id);
                self.tunnel_block_closed(host, block_id, cx);
            }
            SessionEvent::BlockCreated { .. } if !self.host_is_local(host) => {
                self.refresh_port_rows(cx);
            }
            _ => {}
        }
    }

    fn ports_changed(
        &mut self,
        host: &str,
        session: &SessionId,
        block: &BlockId,
        p: &TerminalPorts,
        cx: &mut Context<Self>,
    ) {
        self.store_holders(host, block, p);
        let key = (session.clone(), block.clone());
        // Antes da leitura inicial (terminal novo, host que voltou): só
        // guarda, porque o que já estava aberto não avisa.
        let seen = (host.to_owned(), block.clone());
        if self.ports.pending.contains(&seen) || self.ports.seeded.insert(seen) {
            let w = self.ports.watch.entry(host.to_owned()).or_default();
            w.seed(key, p.tcp_ports());
            cx.notify();
            return;
        }
        let new = self.ports.watch.entry(host.to_owned()).or_default().update(
            key,
            session.as_str(),
            p.tcp_ports(),
        );
        let new: Vec<u16> = new
            .into_iter()
            .filter(|port| self.tunnel_here(host, session, *port).is_none())
            .collect();
        if !new.is_empty() && self.config.notifications.ports {
            self.announce_ports(host, session, block, &new, cx);
        }
        self.refresh_port_rows(cx);
        cx.notify();
    }

    /// O aviso de porta nova: com uma, os botões dela; com várias, a
    /// lista e o app Portas.
    fn announce_ports(
        &mut self,
        host: &str,
        session: &SessionId,
        block: &BlockId,
        new: &[u16],
        cx: &mut Context<Self>,
    ) {
        let where_ = self.port_session_name(host, session);
        let host_label = self.port_host_name(host);
        let [port] = new else {
            let list: Vec<String> = new.iter().map(u16::to_string).collect();
            let title = t!("ports.opened_many", count = new.len(), session = where_);
            let hint = t!(
                "ports.opened_many_hint",
                ports = list.join(", "),
                host = host_label
            );
            let see = NoticeButton::new(t!("ports.see"), |r, w, cx| r.show_ports_app(w, cx));
            return self.show_notice_with(title, hint, vec![see], cx);
        };
        let port = *port;
        let title = t!("ports.opened", port = port, session = where_);
        let hint = match self
            .ports
            .holders
            .get(&(host.to_owned(), block.clone(), port))
        {
            Some(program) => t!("ports.opened_hint", program = program, host = host_label),
            None => host_label,
        };
        let (h1, s1) = (host.to_owned(), session.clone());
        let (h2, s2) = (host.to_owned(), session.clone());
        let (h3, s3) = (host.to_owned(), session.clone());
        let buttons = vec![
            NoticeButton::new(t!("ports.open"), move |r, _, cx| {
                r.open_port(&h1, &s1, port, None, true, cx);
            }),
            NoticeButton::new(t!("ports.forward_only"), move |r, _, cx| {
                r.open_port(&h2, &s2, port, None, false, cx);
            }),
            NoticeButton::new(t!("ports.ignore"), move |r, _, _| {
                if let Some(w) = r.ports.watch.get_mut(&h3) {
                    w.ignore(s3.as_str(), port);
                }
            }),
        ];
        self.show_notice_with(title, hint, buttons, cx);
    }

    pub(super) fn port_session_name(&self, host: &str, session: &SessionId) -> String {
        self.ws
            .session(host, session)
            .map_or_else(|| session.as_str().to_owned(), |s| s.label.clone())
    }

    pub(super) fn port_host_name(&self, host: &str) -> String {
        self.ws
            .host(host)
            .map_or_else(|| host.to_owned(), |h| h.label.clone())
    }

    /// Abre o app Portas (do aviso de várias portas e do chip `+N`).
    pub(super) fn show_ports_app(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !self.shown_apps().contains(&App::Ports) {
            self.toggle_app(App::Ports, window, cx);
        }
    }
}

/// O nome do programa sem o caminho (`/srv/app/server.js` vira
/// `server.js`).
fn short_holder(label: &str) -> String {
    label.rsplit('/').next().unwrap_or(label).to_owned()
}

#[cfg(test)]
mod tests {
    use super::short_holder;

    #[test]
    fn holder_without_path() {
        assert_eq!(short_holder("/srv/app/server.js"), "server.js");
        assert_eq!(short_holder("node"), "node");
    }
}
