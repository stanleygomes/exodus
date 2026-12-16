//! Renomear sessão (dono, 2026-12-16): duplo clique no nome dela na
//! lateral troca o rótulo por um campo; Enter grava no Rex
//! (`session.set_label`, o `session_label_changed` atualiza a lista), Esc
//! desiste. Vazio volta ao nome que o Rex deu.

use exodus_proto::SessionId;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Styled, Window, div, px,
};
use serde_json::json;

use super::Root;
use crate::notes::style;
use crate::text_edit::highlight::Plain;
use crate::text_edit::{EditorEvent, TextEditor};
use crate::workspace::{Host, Session};

/// Tamanho máximo do rótulo no Rex.
const MAX_LABEL: usize = 128;

/// A sessão sendo renomeada e o campo.
pub(super) struct Renaming {
    pub(super) host: String,
    pub(super) session: SessionId,
    pub(super) field: Entity<TextEditor>,
    _sub: gpui::Subscription,
}

impl Root {
    /// Duplo clique no nome: abre o campo com o nome atual.
    pub(super) fn start_rename(
        &mut self,
        host: &str,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(label) = self.ws.session(host, session).map(|s| s.label.clone()) else {
            return;
        };
        let field = cx.new(|cx| TextEditor::new(&label, style::field(""), Box::new(Plain), cx));
        let sub = cx.subscribe_in(
            &field,
            window,
            |r, _, e: &EditorEvent, window, cx| match e {
                EditorEvent::Submit => r.finish_rename(true, window, cx),
                EditorEvent::Escape => r.finish_rename(false, window, cx),
                EditorEvent::Changed => {}
            },
        );
        field.update(cx, |f, cx| {
            f.select_all_text();
            cx.notify();
        });
        let focus = field.focus_handle(cx);
        window.focus(&focus, cx);
        self.renaming = Some(Renaming {
            host: host.to_owned(),
            session: session.clone(),
            field,
            _sub: sub,
        });
        cx.notify();
    }

    /// O nome da sessão, ou o campo de renomear.
    pub(super) fn session_label(&self, host: &Host, s: &Session) -> AnyElement {
        match &self.renaming {
            Some(r) if r.host == host.id && r.session == s.id => div()
                .flex_1()
                .min_w_0()
                .h(px(22.0))
                .rounded(px(5.0))
                .overflow_hidden()
                .font_weight(FontWeight::NORMAL)
                // O clique no campo não recolhe a sessão.
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(r.field.clone())
                .into_any_element(),
            _ => super::attention::named(
                div().child(s.label.to_lowercase()),
                self.session_attention(host, s),
            )
            .into_any_element(),
        }
    }

    /// Clique no cabeçalho recolhe/abre; duplo clique desfaz o primeiro e
    /// abre o campo de renomear.
    pub(super) fn session_click(
        host: &Host,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static {
        let (h, s) = (host.id.clone(), s.id.clone());
        cx.listener(move |this, e: &gpui::ClickEvent, window, cx| {
            this.ws.toggle_session(&h, &s);
            if e.click_count() >= 2 {
                this.start_rename(&h, &s, window, cx);
            }
            cx.notify();
        })
    }

    /// Enter (`save`) grava; Esc só fecha o campo.
    fn finish_rename(&mut self, save: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.renaming.take() else {
            return;
        };
        let label: String = r
            .field
            .read(cx)
            .text()
            .trim()
            .chars()
            .take(MAX_LABEL)
            .collect();
        let unchanged = self
            .ws
            .session(&r.host, &r.session)
            .is_some_and(|s| s.label == label);
        if save
            && !unchanged
            && let Some(control) = self.control(&r.host)
        {
            let fut = control.request(
                "session.set_label", // no-i18n: método do Rex
                json!({ "session_id": r.session, "label": label }),
            );
            cx.background_spawn(async move {
                if let Err(e) = fut.await {
                    tracing::warn!(error = %e, "renomear sessão falhou");
                }
            })
            .detach();
        }
        self.focus_terminal(window, cx);
        cx.notify();
    }
}
