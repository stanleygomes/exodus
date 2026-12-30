//! Ações da casca (atalhos do `exodus_core::keymap` e cliques): nova aba,
//! fechar, reabrir, nova sessão, navegar (arrastar e ordenar: `drag`).
//!
//! As mudanças vão ao server e voltam pelos eventos (o modelo só muda
//! pelo que o Rex conta); a aba criada ou reaberta fica em `pending` e é
//! focada quando aparece.

use exodus_core::config::CloseLastTab;
use exodus_core::keymap::Action;
use exodus_proto::{SessionId, shell_layout};
use gpui::{Context, KeyDownEvent, Window};
use serde_json::json;

use super::undo_toast::Closed;
use super::{Root, keys};
use crate::connection::NEW_SESSION_LABEL;
use crate::workspace::TabKey;
use crate::workspace::layout::Dir;
use crate::workspace::net::{close_window, destroy_session, undo_close};

impl Root {
    pub(super) fn on_capture_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.confirm.is_some() || self.settings.is_some() {
            // O diálogo ou as Configurações respondem (Esc, Ctrl+W fecha
            // o painel, não a aba de trás).
            return;
        }
        if self.close_key(e, window, cx) {
            cx.stop_propagation();
            return;
        }
        let alt_screen = self
            .active_view()
            .and_then(|v| v.terminal().map(|t| t.read(cx).alt_screen()))
            .unwrap_or(false);
        match keys::shell_key(&self.keymap, e, alt_screen) {
            Some(keys::ShellKey::Run(action)) => {
                cx.stop_propagation();
                self.perform(action, window, cx);
            }
            Some(keys::ShellKey::Swallow) => cx.stop_propagation(),
            None => {}
        }
    }

    /// Executa uma ação da casca.
    pub(super) fn perform(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        tracing::debug!(action = %action, "ação");
        match action {
            Action::TabNew => self.new_tab(None, cx),
            Action::TabClose => {
                if let Some(key) = self.active.clone() {
                    self.close_tab(&key, cx);
                }
            }
            Action::PaneSplitRight => self.split_pane(None, false, cx),
            Action::PaneSplitDown => self.split_pane(None, true, cx),
            Action::PaneClose => self.close_pane(None, cx),
            Action::PaneZoom => self.zoom_pane(None, cx),
            Action::PaneFocusLeft => self.focus_dir(Dir::Left, cx),
            Action::PaneFocusRight => self.focus_dir(Dir::Right, cx),
            Action::PaneFocusUp => self.focus_dir(Dir::Up, cx),
            Action::PaneFocusDown => self.focus_dir(Dir::Down, cx),
            Action::PaneResizeLeft => self.resize_dir(Dir::Left, cx),
            Action::PaneResizeRight => self.resize_dir(Dir::Right, cx),
            Action::PaneResizeUp => self.resize_dir(Dir::Up, cx),
            Action::PaneResizeDown => self.resize_dir(Dir::Down, cx),
            Action::TabReopen => self.reopen(cx),
            Action::TabNext => self.cycle(1),
            Action::TabPrev => self.cycle(-1),
            Action::TabGoto(n) => self.goto(n),
            Action::SessionNew => self.new_session(cx),
            Action::SessionSwitch => self.toggle_search(window, cx),
            Action::FileQuickOpen => self.quick_open(window, cx),
            Action::SidebarToggle => self.sidebar = !self.sidebar,
            Action::PanelToggle => self.toggle_panel(window, cx),
            Action::AgentNextWaiting => self.next_waiting(),
            Action::Settings => self.open_settings(window, cx),
            Action::FontBigger => self.zoom_font(Some(1.0), cx),
            Action::FontSmaller => self.zoom_font(Some(-1.0), cx),
            Action::FontReset => self.zoom_font(None, cx),
            _ => {}
        }
        if let Some(key) = self.want.take() {
            self.activate(&key, window, cx);
        }
        cx.notify();
    }

    /// Sessão onde nascem abas novas: a da aba ativa, ou a primeira.
    fn current_session(&self) -> Option<(String, SessionId)> {
        if let Some(k) = &self.active {
            return Some((k.host.clone(), k.session.clone()));
        }
        let host = self.ws.hosts.first()?;
        Some((host.id.clone(), host.sessions.first()?.id.clone()))
    }

    /// Nova aba na sessão dada (ou na atual); sem sessão, cria uma.
    pub(super) fn new_tab(&mut self, at: Option<(String, SessionId)>, cx: &mut Context<Self>) {
        let Some((host, session)) = at.or_else(|| self.current_session()) else {
            return self.new_session(cx);
        };
        // Na pasta do terminal focado (dono, 2026-12-16).
        let options = self.focused_dir(&host).map(|d| json!({ "cwd": d }));
        self.new_tab_with((host, session), None, shell_layout(options), cx);
    }

    /// Nova aba de terminal em `dir` (do disco local: a aba Arquivos), na
    /// sessão local focada ou na primeira do host local.
    pub(super) fn new_tab_in(&mut self, dir: &std::path::Path, cx: &mut Context<Self>) {
        let at = self
            .current_session()
            .filter(|(h, _)| h == super::LOCAL_HOST)
            .or_else(|| {
                let host = self.ws.hosts.iter().find(|h| h.id == super::LOCAL_HOST)?;
                Some((host.id.clone(), host.sessions.first()?.id.clone()))
            });
        let Some(at) = at else {
            return tracing::info!("sem sessão local para a aba nova");
        };
        let options = json!({ "cwd": dir.to_string_lossy() });
        self.new_tab_with(at, None, shell_layout(Some(options)), cx);
    }

    /// Nova aba de `layout` (ex.: um comando) na sessão dada, com nome.
    pub(super) fn new_tab_with(
        &mut self,
        (host, session): (String, SessionId),
        label: Option<&str>,
        layout: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let Some(control) = self.control(&host) else {
            return;
        };
        let fut = control.new_window(&session, label, layout);
        cx.spawn(async move |this, cx| match fut.await {
            Ok(w) => {
                let key = TabKey {
                    host,
                    session,
                    window: w.window_id,
                };
                let _ = this.update(cx, |r, cx| r.expect_tab(key, cx));
            }
            Err(e) => tracing::warn!(error = %e, "nova aba falhou"),
        })
        .detach();
    }

    pub(super) fn expect_tab(&mut self, key: TabKey, cx: &mut Context<Self>) {
        self.pending = Some(key);
        self.model_changed(cx);
    }

    /// Fecha a aba (dá para desfazer). Última aba da sessão: pergunta
    /// antes de fechar a sessão, a menos que `[tabs] close_last =
    /// "keep-session"`.
    pub(super) fn close_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        if key.is_local() {
            return self.close_editor(key, cx);
        }
        if self.close_asks_destroy(key) {
            return self.ask_destroy(key.clone(), cx);
        }
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = close_window(&control, &key.session, &key.window);
        self.send_close(key, (Closed::Tab, futures_box(fut)), cx);
    }

    /// Fechar o último painel de `key` destrói a sessão (e `close_tab`
    /// pergunta antes).
    pub(super) fn close_asks_destroy(&self, key: &TabKey) -> bool {
        let single = self.ws.tab(key).is_none_or(|t| t.panes.is_empty());
        let tabs = self
            .ws
            .session(&key.host, &key.session)
            .map_or(0, |s| s.tabs.len());
        !key.is_local() && single && destroys_session(tabs, self.config.tabs.close_last)
    }

    /// Destrói a sessão da aba (já confirmado; dá para desfazer).
    pub(super) fn destroy_now(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = destroy_session(&control, &key.session);
        self.send_close(key, (Closed::Session, futures_box(fut)), cx);
    }

    /// Manda o fechamento; aceito, mostra o aviso de desfazer.
    fn send_close(&mut self, key: &TabKey, (what, fut): (Closed, BoxFut), cx: &mut Context<Self>) {
        if self.active.as_ref() == Some(key) {
            self.fallback = self.neighbor(key);
        }
        cx.spawn(async move |this, cx| match fut.await {
            Ok(()) => {
                let _ = this.update(cx, |r, cx| r.show_undo(what, cx));
            }
            Err(e) => tracing::warn!(error = %e, "fechar falhou"),
        })
        .detach();
    }

    /// Reabre o último fechado por este client (`client.undo_close`) no
    /// host da aba ativa (cada host guarda os seus).
    pub(super) fn reopen(&mut self, cx: &mut Context<Self>) {
        let host = self
            .active
            .as_ref()
            .map_or(super::LOCAL_HOST.to_owned(), |k| k.host.clone());
        let Some(control) = self.control(&host) else {
            return;
        };
        self.hide_undo(cx);
        let fut = undo_close(&control);
        cx.spawn(async move |this, cx| match fut.await {
            Ok(Some((session, window))) => {
                let _ = this.update(cx, |r, cx| {
                    r.expect_tab(
                        TabKey {
                            host,
                            session,
                            window,
                        },
                        cx,
                    );
                });
            }
            Ok(None) => {}
            Err(e) => tracing::info!(error = %e, "nada para reabrir"),
        })
        .detach();
    }

    /// Sessão nova (com uma aba), no host da aba ativa.
    pub(super) fn new_session(&mut self, cx: &mut Context<Self>) {
        let host = self
            .active
            .as_ref()
            .map_or(super::LOCAL_HOST.to_owned(), |k| k.host.clone());
        let label = self.fresh_session_name(&host);
        self.create_session(&host, &label, cx);
    }

    /// Nome aleatório para uma sessão nova no `host` (`brave-tiger`; dono,
    /// 2026-12-16), diferente dos que o host já tem.
    pub(super) fn fresh_session_name(&self, host: &str) -> String {
        let taken: Vec<&str> = self
            .ws
            .host(host)
            .map(|h| h.sessions.iter().map(|s| s.label.as_str()).collect())
            .unwrap_or_default();
        exodus_core::names::session_name(&taken, exodus_core::names::random_seed())
    }

    pub(super) fn create_session(&mut self, host: &str, label: &str, cx: &mut Context<Self>) {
        self.create_session_with(host, label, shell_layout(None), cx);
    }

    /// Sessão nova com uma aba de `layout` (ex.: um comando já digitado).
    pub(super) fn create_session_with(
        &mut self,
        host: &str,
        label: &str,
        layout: serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        let Some(control) = self.control(host) else {
            return;
        };
        let fut = control.create_session(label, vec![layout]);
        let host = host.to_owned();
        cx.spawn(async move |this, cx| match fut.await {
            Ok(created) => {
                let Some(window) = created.initial_windows.first().map(|w| w.window_id.clone())
                else {
                    return;
                };
                let key = TabKey {
                    host,
                    session: created.session_id,
                    window,
                };
                let _ = this.update(cx, |r, cx| r.expect_tab(key, cx));
            }
            Err(e) => tracing::warn!(error = %e, "nova sessão falhou"),
        })
        .detach();
    }

    /// A lista de sessões chegou; server vazio = cria a sessão padrão
    /// (como o M3 fazia).
    pub(super) fn sessions_loaded(&mut self, host: &str, empty: bool, cx: &mut Context<Self>) {
        self.moses.loaded.insert(host.to_owned());
        // Sessão padrão só no host local: remoto vazio fica vazio.
        if empty && host == super::LOCAL_HOST && !self.created_default && self.initial.is_none() {
            self.created_default = true;
            self.create_session(host, NEW_SESSION_LABEL, cx);
        }
        self.model_changed(cx);
    }
}

/// Fechar uma aba de uma sessão com `tabs` abas destrói a sessão?
const fn destroys_session(tabs: usize, close_last: CloseLastTab) -> bool {
    tabs == 1 && matches!(close_last, CloseLastTab::CloseSession)
}

type BoxFut = std::pin::Pin<Box<dyn std::future::Future<Output = exodus_proto::Result<()>> + Send>>;

fn futures_box(
    f: impl std::future::Future<Output = exodus_proto::Result<()>> + Send + 'static,
) -> BoxFut {
    Box::pin(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_a_ultima_aba_com_close_session_fecha_a_sessao() {
        assert!(destroys_session(1, CloseLastTab::CloseSession));
        assert!(!destroys_session(2, CloseLastTab::CloseSession));
        assert!(!destroys_session(1, CloseLastTab::KeepSession));
        // Sessão que o modelo não conhece: nunca destrói.
        assert!(!destroys_session(0, CloseLastTab::CloseSession));
    }
}
