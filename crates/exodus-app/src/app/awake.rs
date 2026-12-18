//! Café no rodapé da lateral: liga e desliga "manter o computador
//! ligado enquanto o Exodus estiver aberto" (`[power] inhibit_suspend =
//! "always"`, a mesma opção da página Energia). Desligar volta a
//! "nunca"; quem quer só enquanto um agente trabalha escolhe na página.

use exodus_core::config::InhibitSuspend;
use gpui::{Context, IntoElement, StatefulInteractiveElement, Styled, prelude::FluentBuilder};

use super::Root;
use super::chrome;
use super::theme::{self, SELECTED};
use crate::press::Press;

impl Root {
    /// O botão, marcado com a trava ligada.
    pub(super) fn awake_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = self.config.power.inhibit_suspend == InhibitSuspend::Always;
        let tip = if on {
            t!("sidebar.awake_on")
        } else {
            t!("sidebar.awake_off")
        };
        chrome::footer_button("awake", chrome::icon::AWAKE)
            .when(on, |d| d.bg(theme::color(SELECTED)))
            .tooltip(super::history_tip::text(tip))
            .on_press(cx.listener(move |this, _, _, cx| {
                let next = if on {
                    InhibitSuspend::Never
                } else {
                    InhibitSuspend::Always
                };
                this.live
                    .update(cx, |l, cx| l.edit(|c| c.power.inhibit_suspend = next, cx));
            }))
    }
}
