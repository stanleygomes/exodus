//! Os pedidos de fora (`exodus diff a b`, ver [`crate::ipc`]) chegando à
//! janela: o arquivo novo abre no cartão ao lado dos terminais e o diff
//! contra o antigo abre nele; a janela vem para a frente.

use gpui::{Context, Window};

use super::Root;
use crate::ipc::{self, Request};

impl Root {
    /// Escuta os pedidos (só o primeiro Exodus aberto escuta) e atende
    /// os que vieram junto com a abertura.
    pub(super) fn serve_requests(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::unbounded::<Request>();
        for req in ipc::take_queued() {
            let _ = tx.try_send(req);
        }
        match ipc::listen() {
            Ok(Some(listener)) => ipc::serve(listener, move |req| {
                let _ = tx.try_send(req);
            }),
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "não escuta pedidos de fora"),
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(req) = rx.recv().await {
                let gone = this.update_in(cx, |r, window, cx| r.on_request(req, window, cx));
                if gone.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn on_request(&mut self, req: Request, window: &mut Window, cx: &mut Context<Self>) {
        match req {
            Request::Diff { old, new } => {
                self.open_file_card(new, None, window, cx);
                self.compare_in_card(old, window, cx);
            }
        }
        window.activate_window();
    }
}
