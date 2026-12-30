//! O cartão do Moses quando não há conversa para mostrar: o convite para
//! configurar (sem agente) ou o host dele desconectado, com a saída de
//! usar este computador. Sem botão que não leve a algum lugar.

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::Root;
use super::theme::{self, ACCENT, BORDER, HOVER, TEXT_DIM};
use crate::moses::face;
use crate::press::Press as _;
use crate::settings::window::Page;

/// Por que o cartão mostra o estado vazio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Empty {
    /// Sem agente configurado.
    Setup,
    /// O host escolhido não está conectado (ou saiu da lista).
    Offline,
}

impl Root {
    /// O estado vazio na tela, se é ele.
    pub(super) fn moses_empty(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let empty = self.moses.empty?;
        let name = self.config.moses.name().to_owned();
        let (title, text) = match empty {
            Empty::Setup => (
                t!("moses.empty_title", name = name),
                t!("moses.empty_text").to_owned(),
            ),
            Empty::Offline => {
                let host = self.moses_host_label();
                (
                    t!("moses.offline_title", host = host),
                    t!("moses.offline_text", name = name, host = host),
                )
            }
        };
        let buttons = self.empty_buttons(empty, &name, cx);
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .p(px(32.0))
            .child(face::avatar(
                face::LARGE,
                self.config.moses.avatar().as_deref(),
            ))
            .child(
                div()
                    .pt(px(14.0))
                    .text_size(px(24.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(440.0))
                    .text_center()
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .text_color(theme::color(TEXT_DIM))
                    .child(text),
            )
            .child(buttons);
        Some(body.into_any_element())
    }

    /// "Usar este computador" (host fora do ar) e o botão principal.
    fn empty_buttons(&self, empty: Empty, name: &str, cx: &mut Context<Self>) -> AnyElement {
        div()
            .mt(px(10.0))
            .flex()
            .flex_row()
            .gap(px(10.0))
            .when(empty == Empty::Offline, |d| {
                d.child(self.empty_button(
                    "moses-use-local",
                    t!("moses.use_local").to_owned(),
                    false,
                    cx.listener(|this, _, _, cx| this.set_moses_host(super::LOCAL_HOST, cx)),
                ))
            })
            .child(self.empty_button(
                "moses-setup",
                match empty {
                    Empty::Setup => t!("moses.setup", name = name),
                    Empty::Offline => t!("moses.settings").to_owned(),
                },
                empty == Empty::Setup,
                cx.listener(|this, _, window, cx| {
                    this.open_settings_at(Page::Agent, window, cx);
                }),
            ))
            .into_any_element()
    }

    /// Um botão do estado vazio: o principal no destaque, com a seta.
    fn empty_button(
        &self,
        id: &'static str,
        label: String,
        primary: bool,
        click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .h(px(40.0))
            .px(px(20.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded(px(10.0))
            .text_size(px(14.0))
            .font_weight(FontWeight::SEMIBOLD)
            .when(primary, |d| {
                d.bg(theme::color(ACCENT))
                    .hover(|s| s.opacity(0.9))
                    .text_color(gpui::white())
            })
            .when(!primary, |d| {
                d.border_1()
                    .border_color(theme::color(BORDER))
                    .hover(|s| s.bg(theme::color(HOVER)))
            })
            .on_press(click)
            .child(label)
            .when(primary, |d| {
                d.child(
                    gpui::svg()
                        .data(super::chrome::icon::ARROW_RIGHT)
                        .size(px(16.0))
                        .text_color(gpui::white()),
                )
            })
            .into_any_element()
    }
}
