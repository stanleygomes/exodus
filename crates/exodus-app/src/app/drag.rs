//! Arrastar na lateral (sessões e abas) e o menu de ordenação. As
//! ordens novas vão ao server (`session.move`, `session.move_window`;
//! aba para outra sessão, `session.transfer_window`),
//! aplicadas já no modelo para a lista não pular; se um pedido falha, o
//! modelo relê o server. Só o modo de ordenação vai ao `config.toml`.

use exodus_core::sort::SortMode;
use exodus_proto::SessionId;
use gpui::Context;

use super::Root;
use crate::workspace::net::move_session;
use crate::workspace::order::{plan_session_drop, plan_tab_drop, tab_order};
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
    /// Aceita soltar aqui? Tudo só no mesmo host. Sessão: em cabeçalho de
    /// sessão. Aba: numa linha de aba (de qualquer sessão) ou no
    /// cabeçalho de outra sessão (vai para o fim dela).
    pub(super) fn accepts(&self, t: &DropTarget) -> bool {
        if self.host != t.host {
            return false;
        }
        match (self.tab, t.tab) {
            (false, false) | (true, true) => true,
            (true, false) => self.session != t.session,
            (false, true) => false,
        }
    }
}

impl Root {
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
        if d.tab && d.session != target.session {
            self.transfer_tab(d, target, to, cx);
        } else if d.tab {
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
            self.save_config(cx);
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
            self.save_config(cx);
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

    /// Aba solta em outra sessão: `session.transfer_window`, antes da aba
    /// em `to` (numa linha de aba) ou no fim (no cabeçalho). O programa
    /// segue rodando; a aba sai de uma sessão e chega na outra pelos
    /// eventos do server, e continua na tela se era a da tela.
    fn transfer_tab(
        &mut self,
        d: &Dragged,
        target: &DropTarget,
        to: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(window) = self.tab_window_at(&d.host, &d.session, d.from) else {
            return;
        };
        let before = target
            .tab
            .then(|| self.tab_window_at(&target.host, &target.session, to))
            .flatten();
        // Aba de editor é deste app, não do Rex: não tem o que mudar lá.
        let from = TabKey {
            host: d.host.clone(),
            session: d.session.clone(),
            window: window.clone(),
        };
        if from.is_local()
            || before
                .as_ref()
                .is_some_and(|b| b.as_str().starts_with(crate::workspace::LOCAL_PREFIX))
        {
            return;
        }
        let Some(control) = self.control(&d.host) else {
            return;
        };
        if target.tab && self.prefs.tabs != SortMode::Manual {
            self.prefs.tabs = SortMode::Manual;
            self.save_config(cx);
        }
        let arrived = TabKey {
            session: target.session.clone(),
            ..from.clone()
        };
        if self.active.as_ref() == Some(&from) {
            self.expect_tab(arrived, cx);
        }
        let fut = control.transfer_window(&d.session, &window, &target.session, before.as_ref());
        let (host, sessions) = (d.host.clone(), [d.session.clone(), target.session.clone()]);
        cx.spawn(async move |this, cx| {
            let result = fut.await;
            if let Err(e) = &result {
                tracing::warn!(error = %e, "transfer_window falhou");
            }
            // Relê as duas: o server já mandou os eventos, mas a ordem
            // e o foco da que recebeu vêm certos da view.
            let _ = this.update(cx, |r, cx| {
                let fx = sessions
                    .into_iter()
                    .map(|session| Effect::FetchView {
                        host: host.clone(),
                        session,
                    })
                    .collect();
                r.run_effects(fx, cx);
            });
        })
        .detach();
    }

    /// A janela da aba na posição `pos` da tela da sessão.
    fn tab_window_at(
        &self,
        host: &str,
        session: &SessionId,
        pos: usize,
    ) -> Option<exodus_proto::WindowId> {
        let s = self.ws.session(host, session)?;
        let i = *tab_order(s, self.prefs.tabs).get(pos)?;
        Some(s.tabs.get(i)?.window.clone())
    }

    /// Muda a ordenação de sessões (`sessions`) ou de abas.
    pub(super) fn set_sort(&mut self, sessions: bool, mode: SortMode, cx: &mut Context<Self>) {
        if sessions {
            self.prefs.sessions = mode;
        } else {
            self.prefs.tabs = mode;
        }
        self.save_config(cx);
        cx.notify();
    }

    /// Grava a ordenação no `config.toml` (só o `[sessions]`), pelo
    /// config ao vivo (o vigia grava sem eco).
    fn save_config(&mut self, cx: &mut Context<Self>) {
        let prefs = self.prefs.clone();
        self.live
            .update(cx, |l, cx| l.edit(|c| prefs.write_to(&mut c.sessions), cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(
            aba.accepts(&target(true, "b")),
            "aba entre as de outra sessão"
        );
        assert!(
            aba.accepts(&target(false, "b")),
            "aba no cabeçalho de outra"
        );
        assert!(
            !aba.accepts(&target(false, "a")),
            "aba no próprio cabeçalho"
        );
        assert!(sessao.accepts(&target(false, "b")));
        assert!(!sessao.accepts(&target(true, "a")), "sessão numa aba");
        let mut outro = target(false, "b");
        outro.host = "g".into();
        assert!(!sessao.accepts(&outro), "outro host");
    }
}
