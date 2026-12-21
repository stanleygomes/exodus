//! Fechar a sessão inteira pela lateral (dono, 2026-12-17): `×` no
//! cabeçalho da sessão, no hover, ao lado do `+`. Pergunta antes, como
//! fechar a última aba; dá para reabrir por cerca de um minuto.

use exodus_proto::SessionId;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _,
};

use super::Root;
use super::chrome;
use super::confirm::Ask;
use crate::press::Press as _;
use crate::workspace::{Host, Session, TabKey};

impl Root {
    /// Os botões do cabeçalho da sessão no hover: renomear, aba nova e fechar a
    /// sessão (pergunta antes).
    pub(super) fn session_buttons(
        host: &Host,
        s: &Session,
        group: &SharedString,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 3] {
        let (h1, s1) = (host.id.clone(), s.id.clone());
        let (h2, s2) = (host.id.clone(), s.id.clone());
        let (h3, s3) = (host.id.clone(), s.id.clone());
        // Além do duplo clique no nome (dono, 2026-12-20).
        let rename =
            chrome::small_svg_button(format!("session-rename:{}", s.id), chrome::icon::PENCIL)
                .invisible()
                .group_hover(group.clone(), |st| st.visible())
                .tooltip(super::history_tip::text(t!("sidebar.rename_session")))
                .on_press(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.start_rename(&h1, &s1, window, cx);
                }));
        let new = chrome::small_svg_button(format!("session-new:{}", s.id), chrome::icon::PLUS)
            .invisible()
            .group_hover(group.clone(), |st| st.visible())
            .tooltip(super::history_tip::text(t!("action.tab_new")))
            .on_press(cx.listener(move |this, _, _, cx| {
                this.new_tab(Some((h2.clone(), s2.clone())), cx);
            }));
        let close =
            chrome::small_svg_button(format!("session-close:{}", s.id), chrome::icon::CLOSE)
                .invisible()
                .group_hover(group.clone(), |st| st.visible())
                .tooltip(super::history_tip::text(t!("sidebar.close_session")))
                .on_press(cx.listener(move |this, _, _, cx| {
                    this.ask_close_session(&h3, &s3, cx);
                }));
        [
            rename.into_any_element(),
            new.into_any_element(),
            close.into_any_element(),
        ]
    }

    /// Pergunta antes de fechar a sessão inteira (o `×` do cabeçalho).
    pub(super) fn ask_close_session(
        &mut self,
        host: &str,
        session: &SessionId,
        cx: &mut Context<Self>,
    ) {
        let Some(s) = self.ws.session(host, session) else {
            return;
        };
        let active = self
            .active
            .clone()
            .filter(|k| k.host == host && k.session == *session);
        let window = s.tabs.first().map(|t| t.window.clone());
        let Some(key) = active.or_else(|| {
            window.map(|window| TabKey {
                host: host.to_owned(),
                session: session.clone(),
                window,
            })
        }) else {
            return;
        };
        let label = s.label.clone();
        self.open_confirm(Ask::CloseSession(key), label, cx);
    }
}
