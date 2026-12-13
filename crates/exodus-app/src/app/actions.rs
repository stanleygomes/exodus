//! Ações da casca (atalhos do `exodus_core::keymap` e cliques): nova aba,
//! fechar, reabrir, nova sessão, navegar, arrastar, ordenar.
//!
//! As mudanças vão ao server e voltam pelos eventos (o modelo só muda
//! pelo que o Rex conta); a aba criada ou reaberta fica em `pending` e é
//! focada quando aparece.

use exodus_core::config::CloseLastTab;
use exodus_core::keymap::Action;
use exodus_core::sort::SortMode;
use exodus_proto::{SessionId, shell_layout};
use gpui::{Context, KeyDownEvent, Window};

use super::{Root, keys};
use crate::connection::NEW_SESSION_LABEL;
use crate::workspace::net::{close_window, destroy_session, move_session, undo_close};
use crate::workspace::order::{plan_session_drop, plan_tab_drop};
use crate::workspace::{Effect, TabKey};

/// Onde se pode soltar algo na lateral.
#[derive(Debug, Clone)]
pub(super) struct DropTarget {
    /// Host.
    pub host: String,
    /// Sessão (do cabeçalho ou da aba).
    pub session: SessionId,
    /// É uma linha de aba (`false` = cabeçalho de sessão).
    pub tab: bool,
}

/// Lista ou aba arrastada na lateral.
#[derive(Debug, Clone)]
pub(super) struct Dragged {
    /// Host.
    pub host: String,
    /// Sessão (da aba, ou a arrastada).
    pub session: SessionId,
    /// Posição na tela de onde saiu.
    pub from: usize,
    /// É uma aba (`false` = sessão).
    pub tab: bool,
    /// Texto do fantasma.
    pub label: gpui::SharedString,
}

impl Dragged {
    /// Aceita soltar aqui? Sessão só em cabeçalho de sessão do mesmo host;
    /// aba só em linha de aba da mesma sessão.
    pub(super) fn accepts(&self, t: &DropTarget) -> bool {
        self.tab == t.tab && self.host == t.host && (!self.tab || self.session == t.session)
    }
}

impl Root {
    pub(super) fn on_capture_key(
        &mut self,
        e: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.confirm.is_some() {
            return; // o diálogo responde (Enter/Esc) e engole o resto
        }
        match keys::shell_key(&self.keymap, e) {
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
            Action::TabReopen => self.reopen(cx),
            Action::TabNext => self.cycle(1),
            Action::TabPrev => self.cycle(-1),
            Action::TabGoto(n) => self.goto(n),
            Action::SessionNew => self.new_session(cx),
            Action::SessionSwitch => self.toggle_search(window, cx),
            Action::SidebarToggle => self.sidebar = !self.sidebar,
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
        let Some(control) = self.control(&host) else {
            return;
        };
        let fut = control.new_window(&session, None, shell_layout(None));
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

    fn expect_tab(&mut self, key: TabKey, cx: &mut Context<Self>) {
        self.pending = Some(key);
        self.model_changed(cx);
    }

    /// Fecha a aba (dá para desfazer). Última aba da sessão: pergunta
    /// antes de fechar a sessão, a menos que `[tabs] close_last =
    /// "keep-session"`.
    pub(super) fn close_tab(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let tabs = self
            .ws
            .session(&key.host, &key.session)
            .map_or(0, |s| s.tabs.len());
        if destroys_session(tabs, self.config.tabs.close_last) {
            return self.ask_destroy(key.clone(), cx);
        }
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = close_window(&control, &key.session, &key.window);
        self.send_close(key, futures_box(fut), cx);
    }

    /// Destrói a sessão da aba (já confirmado; dá para desfazer).
    pub(super) fn destroy_now(&mut self, key: &TabKey, cx: &mut Context<Self>) {
        let Some(control) = self.control(&key.host) else {
            return;
        };
        let fut = destroy_session(&control, &key.session);
        self.send_close(key, futures_box(fut), cx);
    }

    /// Manda o fechamento; só conta para o "reabrir" se o server aceitou.
    fn send_close(&mut self, key: &TabKey, fut: BoxFut, cx: &mut Context<Self>) {
        if self.active.as_ref() == Some(key) {
            self.fallback = self.neighbor(key);
        }
        cx.spawn(async move |this, cx| match fut.await {
            Ok(()) => {
                let _ = this.update(cx, |r, cx| {
                    r.closed += 1;
                    cx.notify();
                });
            }
            Err(e) => tracing::warn!(error = %e, "fechar falhou"),
        })
        .detach();
    }

    /// Reabre o último fechado por este client (`client.undo_close`).
    pub(super) fn reopen(&mut self, cx: &mut Context<Self>) {
        let host = super::LOCAL_HOST.to_owned();
        let Some(control) = self.control(&host) else {
            return;
        };
        let fut = undo_close(&control);
        cx.spawn(async move |this, cx| match fut.await {
            Ok(Some((session, window))) => {
                let _ = this.update(cx, |r, cx| {
                    r.closed = r.closed.saturating_sub(1);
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
        let n = self.ws.host(&host).map_or(0, |h| h.sessions.len()) + 1;
        self.create_session(&host, &format!("sessão {n}"), cx);
    }

    fn create_session(&mut self, host: &str, label: &str, cx: &mut Context<Self>) {
        let Some(control) = self.control(host) else {
            return;
        };
        let fut = control.create_session(label, vec![shell_layout(None)]);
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
        if empty && !self.created_default && self.initial.is_none() {
            self.created_default = true;
            self.create_session(host, NEW_SESSION_LABEL, cx);
        }
        self.model_changed(cx);
    }

    /// Soltou algo arrastado na posição `to` (na tela) de um alvo: a lista
    /// de sessões de `host` (`tab_target = false`) ou as abas da sessão
    /// `session`. Alvo do outro tipo é ignorado.
    pub(super) fn drop_on(
        &mut self,
        d: &Dragged,
        target: &DropTarget,
        to: usize,
        cx: &mut Context<Self>,
    ) {
        if !d.accepts(target) {
            return;
        }
        if d.tab {
            self.drop_tab(d, to, cx);
        } else {
            self.drop_session(d, to, cx);
        }
        cx.notify();
    }

    /// Sessão solta: `session.move` no server (a ordem sincroniza entre
    /// clients), aplicado já no modelo; se falhar, relê o host.
    fn drop_session(&mut self, d: &Dragged, to: usize, cx: &mut Context<Self>) {
        let Some(h) = self.ws.host(&d.host) else {
            return;
        };
        let Some(plan) = plan_session_drop(h, &self.prefs, d.from, to) else {
            return;
        };
        let Some(control) = self.control(&d.host) else {
            return;
        };
        if self.prefs.sessions != SortMode::Manual {
            self.prefs.sessions = SortMode::Manual;
            self.save_config();
        }
        let futs: Vec<_> = plan
            .moves
            .iter()
            .map(|(s, before)| {
                self.ws.move_session(&d.host, s, before.as_ref());
                move_session(&control, s, before.as_ref())
            })
            .collect();
        let host = d.host.clone();
        cx.spawn(async move |this, cx| {
            for fut in futs {
                if let Err(e) = fut.await {
                    tracing::warn!(error = %e, "session.move falhou: relendo o host");
                    let _ = this.update(cx, |r, cx| r.resync_host(&host, cx));
                    return;
                }
            }
        })
        .detach();
    }

    fn drop_tab(&mut self, d: &Dragged, to: usize, cx: &mut Context<Self>) {
        let Some(session) = self.ws.session(&d.host, &d.session) else {
            return;
        };
        let Some(plan) = plan_tab_drop(session, self.prefs.tabs, d.from, to) else {
            return;
        };
        let Some(control) = self.control(&d.host) else {
            return;
        };
        if self.prefs.tabs != SortMode::Manual {
            self.prefs.tabs = SortMode::Manual;
            self.save_config();
        }
        let id = d.session.clone();
        // A ordem nova já na tela (sem pular de volta à do server até o
        // evento chegar); se um move falhar, relê a sessão.
        self.ws.reorder_tabs(&d.host, &id, &plan.order);
        let futs: Vec<_> = plan
            .moves
            .iter()
            .map(|(w, before)| control.move_window(&id, w, before.as_ref()))
            .collect();
        let host = d.host.clone();
        cx.spawn(async move |this, cx| {
            for fut in futs {
                if let Err(e) = fut.await {
                    tracing::warn!(error = %e, "move_window falhou: relendo a sessão");
                    let _ = this.update(cx, |r, cx| {
                        let session = id.clone();
                        r.run_effects(vec![Effect::FetchView { host, session }], cx);
                    });
                    return;
                }
            }
        })
        .detach();
    }

    /// Muda a ordenação de sessões (`sessions`) ou de abas.
    pub(super) fn set_sort(&mut self, sessions: bool, mode: SortMode, cx: &mut Context<Self>) {
        if sessions {
            self.prefs.sessions = mode;
        } else {
            self.prefs.tabs = mode;
        }
        self.save_config();
        cx.notify();
    }

    /// Grava a ordenação no `config.toml` (só o `[sessions]`).
    fn save_config(&mut self) {
        let Some(paths) = &self.paths else { return };
        if let Err(e) = self.prefs.save(&mut self.config, paths) {
            tracing::warn!(error = %e, "não gravou o config.toml");
        }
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

    #[test]
    fn soltar_so_no_alvo_do_mesmo_tipo() {
        let sid = |s: &str| SessionId(s.to_owned());
        let dragged = |tab, session| Dragged {
            host: "h".into(),
            session: sid(session),
            from: 0,
            tab,
            label: "x".into(),
        };
        let target = |tab, session| DropTarget {
            host: "h".into(),
            session: sid(session),
            tab,
        };
        let (aba, sessao) = (dragged(true, "a"), dragged(false, "a"));
        assert!(aba.accepts(&target(true, "a")));
        assert!(!aba.accepts(&target(false, "a")), "aba no cabeçalho");
        assert!(!aba.accepts(&target(true, "b")), "aba de outra sessão");
        assert!(sessao.accepts(&target(false, "b")));
        assert!(!sessao.accepts(&target(true, "a")), "sessão numa aba");
        let mut outro = target(false, "b");
        outro.host = "g".into();
        assert!(!sessao.accepts(&outro), "outro host");
    }
}
