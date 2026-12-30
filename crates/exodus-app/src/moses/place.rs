//! Onde o agente roda, no perfil (dono, 2026-12-30): um chip com o host
//! ("Neste computador", "Em vps ▾") que abre a lista dos hosts para trocar
//! na hora. A conversa do host anterior continua viva lá.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, px,
};

use super::view::{MosesEvent, MosesView};
use crate::app::chrome::icon;
use crate::app::theme::{self, ACCENT, BORDER, HOVER, ROW_RADIUS, TEXT_DIM};
use crate::press::Press as _;

/// Um host da lista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostChoice {
    /// O id no modelo (`local` = este computador).
    pub id: String,
    /// O nome.
    pub label: String,
    /// Conectado agora.
    pub online: bool,
    /// É onde o agente roda.
    pub current: bool,
}

impl MosesView {
    /// O chip e, aberto, a lista.
    pub(super) fn place(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.hosts.iter().find(|h| h.current);
        let text = match current {
            Some(h) if h.id != crate::app::LOCAL_HOST => t!("moses.on_host", host = h.label),
            _ => t!("moses.on_local").to_owned(),
        };
        let can_pick = self.hosts.len() > 1;
        let chip = div()
            .id("moses-place")
            .mt(px(6.0))
            .h(px(24.0))
            .px(px(10.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .rounded_full()
            .border_1()
            .border_color(theme::color(BORDER))
            .text_size(px(11.5))
            .text_color(theme::color(TEXT_DIM))
            .child(text)
            .when(can_pick, |d| {
                d.hover(|s| s.bg(theme::color(HOVER)))
                    .on_press(cx.listener(|v, _, _, cx| {
                        v.picking = !v.picking;
                        cx.notify();
                    }))
                    .child(
                        gpui::svg()
                            .data(icon::CHEVRON_DOWN)
                            .size(px(11.0))
                            .text_color(theme::color(TEXT_DIM)),
                    )
            });
        div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .child(chip)
            .when(self.picking && can_pick, |d| d.child(self.place_list(cx)))
            .into_any_element()
    }

    fn place_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.hosts.iter().map(|h| self.place_row(h, cx));
        div()
            .mt(px(6.0))
            .w_full()
            .p(px(4.0))
            .rounded(px(theme::CARD_RADIUS))
            .border_1()
            .border_color(theme::color(BORDER))
            .flex()
            .flex_col()
            .children(rows)
            .child(
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .text_size(px(11.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(t!("moses.place_hint")),
            )
            .into_any_element()
    }

    /// Um host da lista: o clique troca.
    fn place_row(&self, h: &HostChoice, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let id = h.id.clone();
        let detail = if h.online {
            None
        } else {
            Some(t!("moses.host_offline"))
        };
        div()
            .id(SharedString::from(format!("moses-place-{}", h.id)))
            .px(px(10.0))
            .py(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(ROW_RADIUS))
            .hover(|s| s.bg(theme::color(HOVER)))
            .on_press(cx.listener(move |v, _, _, cx| {
                v.picking = false;
                cx.emit(MosesEvent::SetHost(id.clone()));
                cx.notify();
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(12.5)).truncate().child(host_name(h)))
                    .children(detail.map(|d| {
                        div()
                            .text_size(px(11.0))
                            .text_color(theme::color(TEXT_DIM))
                            .child(d)
                    })),
            )
            .child(
                gpui::svg()
                    .data(icon::CHECK)
                    .size(px(14.0))
                    .text_color(if h.current {
                        theme::color(ACCENT)
                    } else {
                        gpui::transparent_black()
                    }),
            )
    }
}

/// O nome na lista: "Este computador" para o local.
fn host_name(h: &HostChoice) -> String {
    if h.id == crate::app::LOCAL_HOST {
        t!("moses.this_computer").to_owned()
    } else {
        h.label.clone()
    }
}
