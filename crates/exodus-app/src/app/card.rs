//! Coluna principal: a barra de título (ícone + sessão › nome — título +
//! fechar, no lugar do cabeçalho do cartão) e o cartão inset do terminal,
//! sempre opaco.

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use super::chrome::{self, Side};
use super::theme::{self, BORDER, CARD_BG, CARD_MARGIN, CARD_RADIUS, TEXT_DIM};
use super::{Root, TITLEBAR_H};
use crate::terminal_view::Status;
use crate::workspace::order::display_name;

impl Root {
    /// Barra de título da coluna principal (arrasta a janela): o que a
    /// aba ativa é (ícone, sessão › nome, título) e os botões da janela.
    /// Ela faz o papel do cabeçalho do cartão (que saiu).
    pub(super) fn main_titlebar(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let left = (!self.sidebar).then(|| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .children(chrome::window_buttons(Side::Left, window, cx))
                .child(self.sidebar_toggle(cx))
                .child(self.plus_button("main-plus", cx))
        });
        chrome::draggable(
            div()
                .group("card-head")
                .h(px(TITLEBAR_H))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(if self.sidebar { CARD_MARGIN + 4.0 } else { 4.0 }))
                .children(left)
                .child(self.tab_heading(cx))
                .children(chrome::window_buttons(Side::Right, window, cx)),
        )
    }

    /// Ícone, `sessão › nome — título` e o estado da conexão da aba ativa;
    /// o × de fechar a aba aparece com o mouse em cima.
    fn tab_heading(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tab = self.active.as_ref().and_then(|k| self.ws.tab(k));
        let session = self.active.as_ref().and_then(|k| {
            let host = self.ws.hosts.iter().find(|h| h.id == k.host)?;
            let s = host.sessions.iter().find(|s| s.id == k.session)?;
            Some(s.label.to_lowercase())
        });
        let name = tab.map(|t| display_name(t).to_owned());
        let title = tab
            .map(|t| t.title.clone())
            .filter(|t| !t.is_empty() && Some(t) != name.as_ref());
        let key = self.active.clone();
        let close = key.map(|key| {
            chrome::small_svg_button("card-close", chrome::icon::CLOSE)
                .invisible()
                .group_hover("card-head", |st| st.visible())
                .on_click(cx.listener(move |this, _, _, cx| this.close_tab(&key, cx)))
        });
        let dim = theme::color(TEXT_DIM);
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .text_size(px(14.0))
            .children(tab.map(|t| super::badge::sized_badge(&t.detection, false, 18.0)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .children(session.map(|s| {
                        div()
                            .text_color(dim)
                            .child(format!("{s}  ›  "))
                            .into_any_element()
                    }))
                    .flex()
                    .flex_row()
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::MEDIUM)
                            .children(name),
                    )
                    .children(title.map(|t| {
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(dim)
                            .child(format!("  —  {t}"))
                    })),
            )
            .children(
                self.status_text(cx)
                    .map(|s| div().flex_none().text_color(dim).child(s)),
            )
            .children(close)
            .child(div().flex_1())
    }

    /// Recolhe/mostra a lateral (Ctrl+Shift+B).
    pub(super) fn sidebar_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        chrome::svg_button("sidebar-toggle", chrome::icon::SIDEBAR).on_click(cx.listener(
            |this, _, _, cx| {
                this.sidebar = !this.sidebar;
                cx.notify();
            },
        ))
    }

    /// `+`: nova aba na sessão atual.
    pub(super) fn plus_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        chrome::svg_button(id, chrome::icon::PLUS)
            .on_click(cx.listener(|this, _, _, cx| this.new_tab(None, cx)))
    }

    /// O cartão do terminal.
    pub(super) fn card(&self) -> impl IntoElement + use<> {
        let body = match self.active_view() {
            Some(view) => div().size_full().child(view.any_view()),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.0))
                .text_color(theme::color(TEXT_DIM))
                .child(self.empty_text()),
        };
        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .pl(px(CARD_MARGIN))
            .when(!self.panel.open, |d| d.pr(px(CARD_MARGIN)))
            .pb(px(CARD_MARGIN))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .rounded(px(CARD_RADIUS))
                    .border_1()
                    .border_color(theme::color(BORDER))
                    .overflow_hidden()
                    .bg(theme::solid(CARD_BG))
                    .child(div().flex_1().min_h_0().child(body)),
            )
    }

    fn empty_text(&self) -> String {
        if let Some(e) = &self.view_error {
            return format!("terminal não abriu: {e}");
        }
        match self.ws.hosts.first().map(|h| &h.status) {
            Some(crate::workspace::HostStatus::Offline(why)) => format!("sem conexão: {why}"),
            Some(crate::workspace::HostStatus::Connecting) => "conectando…".to_owned(),
            _ if self.ws.all_tabs().is_empty() => "nenhuma aba: Ctrl+Shift+T abre uma".to_owned(),
            _ => "abrindo…".to_owned(),
        }
    }

    fn status_text(&self, cx: &Context<Self>) -> Option<String> {
        let view = self.active_view()?;
        let view = view.terminal()?;
        match view.read(cx).status() {
            Status::Connecting => Some("conectando…".to_owned()),
            Status::Reconnecting => Some("reconectando…".to_owned()),
            Status::Exited(code) => Some(format!("saiu ({code})")),
            Status::Closed(why) => Some(why.clone()),
            Status::Live => None,
        }
    }
}
