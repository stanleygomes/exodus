//! Os pedidos da API (`exodus diff`, `exodus status`…, ver [`crate::ipc`])
//! chegando à janela, que responde a cada um.

use exodus_cli::api::AppCall;
use exodus_cli::protocol::ApiError;
use gpui::{Context, Window};
use serde_json::{Value, json};

use super::Root;
use crate::ipc::{self, Incoming, Outcome};
use crate::notify::Cmd;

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
        check_files(&call)?;
        let out = match call {
            AppCall::Status => {
                return Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "pid": std::process::id(),
                }));
            }
            AppCall::Tabs => return Ok(self.api_tabs()),
            AppCall::Agents => return Ok(self.api_agents()),
            AppCall::Themes => return Ok(self.api_themes(cx)),
            AppCall::SetTheme { name, show } => return self.api_set_theme(&name, show, cx),
            // O socket atende (a conexão vira a dos eventos).
            AppCall::Events => return Ok(Value::Null),
            AppCall::Focus { host, session, tab } => {
                return self.api_focus(
                    host.as_deref(),
                    session.as_deref(),
                    tab.as_deref(),
                    window,
                    cx,
                );
            }
            AppCall::Notify { title, body } => {
                let title = title.unwrap_or_else(|| "Exodus".to_owned()); // no-i18n: nome do app
                self.notifier(cx).send(Cmd::Plain(title, body));
                return Ok(Value::Null);
            }
            AppCall::Diff { old, new } => {
                self.open_file_card(new, None, window, cx);
                self.compare_in_card(old, window, cx);
                Value::Null
            }
            AppCall::Open { path, line, col } => {
                let at = line.map(|l| (l, col.unwrap_or(1)));
                self.open_file_card(path, at, window, cx);
                Value::Null
            }
            AppCall::Show { text, name } => {
                let (stem, ext) = scratch_name(name.as_deref());
                let path = super::scratch::write_scratch(&stem, &ext, &text)
                    .map_err(|e| ApiError::failed(e.to_string()))?;
                self.open_file_card(path.clone(), None, window, cx);
                json!({ "path": path.to_string_lossy() })
            }
        };
        window.activate_window();
        Ok(out)
    }
}

/// Os arquivos do pedido existem (o comando confere, mas o socket aceita
/// qualquer um).
fn check_files(call: &AppCall) -> Result<(), ApiError> {
    let files = match call {
        AppCall::Diff { old, new } => vec![old, new],
        AppCall::Open { path, .. } => vec![path],
        _ => Vec::new(),
    };
    match files.into_iter().find(|f| !f.is_file()) {
        Some(f) => Err(ApiError::failed(format!("not a file: {}", f.display()))), // no-i18n: protocolo
        None => Ok(()),
    }
}

/// Nome e extensão seguros para o rascunho do `show` (só letras, números,
/// `-` e `_`); sem nome, `show.txt`.
fn scratch_name(name: Option<&str>) -> (String, String) {
    let clean = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
            .take(40)
            .collect()
    };
    let base = name.and_then(|n| n.rsplit('/').next()).unwrap_or_default();
    let (stem, ext) = base.rsplit_once('.').unwrap_or((base, ""));
    let (stem, ext) = (clean(stem), clean(ext));
    let pick = |s: String, d: &str| if s.is_empty() { d.to_owned() } else { s };
    (pick(stem, "show"), pick(ext, "txt")) // no-i18n: nome de arquivo
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_do_rascunho_sem_surpresa() {
        let n = |s: Option<&str>| scratch_name(s);
        assert_eq!(n(None), ("show".into(), "txt".into()));
        assert_eq!(n(Some("result.json")), ("result".into(), "json".into()));
        assert_eq!(n(Some("../../etc/passwd")), ("passwd".into(), "txt".into()));
        assert_eq!(n(Some("a b.tar.gz")), ("abtar".into(), "gz".into()));
    }
}
