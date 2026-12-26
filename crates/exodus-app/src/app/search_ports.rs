//! As portas na busca global (dono, 2026-12-26: no lugar do app Portas e
//! dos avisos). "Abrir porta… ›" e o `+N` do chip abrem a lista das
//! portas que os programas dos terminais remotos ouvem; Enter abre no
//! navegador. Um número digitado vira "Abrir a porta N" na sessão do
//! terminal focado (container de `docker compose up -d`, que nenhum
//! terminal ouve).

use exodus_core::ports::parse_port;
use gpui::{Context, Window};

use super::Root;
use super::search_list::{Pick, Row, Sub};

impl Root {
    /// As portas dos terminais remotos e as abertas por este app, uma
    /// linha por (host, sessão, porta); a com túnel aqui tem ✓.
    pub(super) fn port_rows(&self) -> Vec<Row> {
        let mut seen = Vec::new();
        for (host, watch) in &self.ports.watch {
            for ((session, block), ports) in watch.all() {
                for port in ports {
                    let program = self
                        .ports
                        .holders
                        .get(&(host.clone(), block.clone(), *port));
                    seen.push((host.clone(), session.clone(), *port, program.cloned()));
                }
            }
        }
        for t in &self.ports.ours {
            seen.push((t.host.clone(), t.session.clone(), t.remote, None));
        }
        seen.sort_by(|a, b| (&a.1, a.2).cmp(&(&b.1, b.2)));
        seen.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1 && a.2 == b.2);
        seen.into_iter()
            .map(|(host, session, port, program)| {
                let local = self.tunnel_here(&host, &session, port);
                let mut detail = vec![self.port_session_name(&host, &session)];
                detail.extend(program);
                detail.extend(local.map(|l| format!("localhost:{l}"))); // no-i18n: endereço
                Row::new(Pick::Port(host, session, port), port.to_string())
                    .detail(detail.join(" · "))
                    .current(local.is_some())
            })
            .collect()
    }

    /// Com um número digitado que não está na lista: a linha que abre essa
    /// porta na sessão do terminal focado (se for de host remoto).
    pub(super) fn typed_port(&self, query: &str, rows: &mut Vec<Row>) {
        let Some(port) = parse_port(query) else {
            return;
        };
        let Some(key) = self
            .active
            .as_ref()
            .filter(|k| !self.host_is_local(&k.host))
        else {
            return;
        };
        let pick = Pick::Port(key.host.clone(), key.session.clone(), port);
        if rows.iter().any(|r| r.pick == pick) {
            return;
        }
        let session = self.port_session_name(&key.host, &key.session);
        let title = t!("search.open_port", port = port, session = session);
        rows.insert(0, Row::new(pick, title));
    }

    /// Abre a busca já na lista de portas (o `+N` do chip).
    pub(super) fn search_ports(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_none() {
            self.toggle_search(window, cx);
        }
        self.enter_sub(Sub::Ports, cx);
    }
}
