//! Os pedidos da API (`exodus diff`, `exodus status`…, ver [`crate::ipc`])
//! chegando à janela, que responde a cada um.

use exodus_cli::api::AppCall;
use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Root;
use crate::ipc::{self, Incoming, Outcome};

impl Root {
    /// Escuta os pedidos (só o primeiro Exodus aberto escuta) e atende
    /// os que vieram junto com a abertura.
    pub(super) fn serve_requests(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::unbounded::<Incoming>();
        for call in ipc::take_queued() {
            let _ = tx.try_send(Incoming { call, reply: None });
        }
        match ipc::listen() {
            Ok(Some(listener)) => ipc::serve(listener, move |inc| {
                let _ = tx.try_send(inc);
            }),
            Ok(None) => {}
            Err(e) => tracing::warn!(error = %e, "não escuta pedidos de fora"),
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(inc) = rx.recv().await {
                let call = inc.call.clone();
                let out = this.update_in(cx, |r, window, cx| r.on_request(call, window, cx));
                let Ok(outcome) = out else {
                    break;
                };
                inc.answer(outcome);
            }
        })
        .detach();
    }

    fn on_request(
        &mut self,
        call: AppCall,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Outcome {
        match call {
            AppCall::Diff { old, new } => {
                self.open_file_card(new, None, window, cx);
                self.compare_in_card(old, window, cx);
                window.activate_window();
                Ok(Value::Null)
            }
            AppCall::Status => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "pid": std::process::id(),
            })),
        }
    }
}
