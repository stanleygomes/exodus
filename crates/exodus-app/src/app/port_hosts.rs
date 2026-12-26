//! Portas e túneis quando um host cai, volta ou perde uma sessão.

use exodus_proto::SessionId;
use gpui::Context;

use super::Root;

impl Root {
    /// O host caiu: as portas de lá não valem mais (os túneis ficam e
    /// voltam a funcionar quando ele voltar).
    pub(super) fn ports_host_lost(&mut self, host: &str) {
        if let Some(w) = self.ports.watch.get_mut(host) {
            w.clear();
        }
        self.ports.seeded.retain(|(h, _)| h != host);
        self.ports.holders.retain(|(h, _, _), _| h != host);
    }

    /// A sessão acabou: os túneis e as portas dela saem.
    pub(super) fn ports_session_gone(
        &mut self,
        host: &str,
        session: &SessionId,
        cx: &mut Context<Self>,
    ) {
        self.ports
            .ours
            .retain(|t| t.host != host || t.session != *session);
        if let Some(w) = self.ports.watch.get_mut(host) {
            let gone: Vec<_> = w
                .all()
                .map(|(k, _)| k.clone())
                .filter(|(s, _)| s == session)
                .collect();
            for key in &gone {
                w.forget(key);
            }
        }
        self.refresh_port_rows(cx);
        cx.notify();
    }

    /// O host voltou: os túneis seguem pela conexão nova. Sem retomar o
    /// client antigo, os blocos ficaram sem dono: este app os toma de
    /// volta. Túnel fechado enquanto o host estava fora (o evento se
    /// perdeu) sai da lista e para de escutar aqui.
    pub(super) fn ports_host_connected(&mut self, host: &str, cx: &mut Context<Self>) {
        self.refresh_port_rows(cx);
        let Some(control) = self.control(host) else {
            return;
        };
        for t in self.ports.ours.iter().filter(|t| t.host == host) {
            t.forward.set_control(control.clone());
            let block = t.forward.block().clone();
            let listed = control.list_blocks(&t.session);
            let take = (!control.resumed()).then(|| {
                let blocks = [block.clone()];
                control.own_block(&t.session, &blocks, exodus_proto::OwnMode::Take)
            });
            let host = host.to_owned();
            cx.spawn(async move |this, cx| {
                let alive = match listed.await {
                    Ok(blocks) => blocks.iter().any(|b| b.block_id == block),
                    // Sem resposta não dá para saber: fica.
                    Err(_) => true,
                };
                let taken = match take {
                    Some(fut) => fut
                        .await
                        .map_err(|e| tracing::warn!(error = %e, "não deu para retomar o túnel"))
                        .is_ok(),
                    None => true,
                };
                if !alive || !taken {
                    let _ = this.update(cx, |r, cx| r.tunnel_block_closed(&host, &block, cx));
                }
            })
            .detach();
        }
    }
}
