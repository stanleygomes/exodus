//! Arrastar na lateral (sessões e abas) e o menu de ordenação. As
//! ordens novas vão ao server (`session.move`, `session.move_window`),
//! aplicadas já no modelo para a lista não pular; se um pedido falha, o
//! modelo relê o server. Só o modo de ordenação vai ao `config.toml`.

use exodus_core::sort::SortMode;
use exodus_proto::SessionId;
use gpui::Context;

use super::Root;
use crate::workspace::Effect;
use crate::workspace::net::move_session;
use crate::workspace::order::{plan_session_drop, plan_tab_drop};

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
        assert!(!aba.accepts(&target(false, "a")), "aba no cabeçalho");
        assert!(!aba.accepts(&target(true, "b")), "aba de outra sessão");
        assert!(sessao.accepts(&target(false, "b")));
        assert!(!sessao.accepts(&target(true, "a")), "sessão numa aba");
        let mut outro = target(false, "b");
        outro.host = "g".into();
        assert!(!sessao.accepts(&outro), "outro host");
    }
}
