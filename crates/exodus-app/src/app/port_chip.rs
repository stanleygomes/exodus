//! O chip `⇄ porta` no cabeçalho dos painéis de host remoto (dono,
//! 2026-12-26): um por porta que um programa do terminal ouve, até
//! [`MAX_CHIPS`]; o resto vira `+N`, que abre o app Portas. Apagado sem
//! túnel, no destaque com túnel nesta máquina (deste app ou de outro
//! client). Clicar abre a porta no navegador (cria o túnel se faltar).

use exodus_proto::BlockId;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};

use super::theme::{self, ACCENT, GROUP_BG, HOVER, TEXT_DIM};
use super::{Root, TabKey};
use crate::press::Press;

/// Quantas portas aparecem como chip antes do `+N`.
const MAX_CHIPS: usize = 2;

impl Root {
    /// Os chips do cabeçalho do painel: o do git e os das portas.
    pub(super) fn pane_chips(
        &self,
        key: &TabKey,
        pane: &crate::workspace::Tab,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let git = self.git_chip(key, pane, block, cx);
        let mut out: Vec<AnyElement> = git.into_iter().map(IntoElement::into_any_element).collect();
        out.extend(self.port_chips(key, block, cx));
        out
    }

    /// Os chips das portas do painel `block` (nada em host local).
    pub(super) fn port_chips(
        &self,
        key: &TabKey,
        block: &BlockId,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.host_is_local(&key.host) {
            return Vec::new();
        }
        let Some(watch) = self.ports.watch.get(&key.host) else {
            return Vec::new();
        };
        let ports = watch.ports(&(key.session.clone(), block.clone())).to_vec();
        let mut out: Vec<AnyElement> = ports
            .iter()
            .take(MAX_CHIPS)
            .map(|port| self.port_chip(key, block, *port, cx).into_any_element())
            .collect();
        if ports.len() > MAX_CHIPS {
            let more = ports.len() - MAX_CHIPS;
            out.push(
                chip(format!("port-more:{block}"), false)
                    .tooltip(super::history_tip::text(t!("ports.chip_more_tip")))
                    .on_press(cx.listener(|this, _, window, cx| this.show_ports_app(window, cx)))
                    .child(format!("+{more}")) // no-i18n: contador
                    .into_any_element(),
            );
        }
        out
    }

    fn port_chip(
        &self,
        key: &TabKey,
        block: &BlockId,
        port: u16,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let local = self.tunnel_here(&key.host, &key.session, port);
        let tip = match local {
            Some(l) => t!("ports.chip_open_tip", local = l),
            None => t!("ports.chip_tip", port = port),
        };
        let (host, session) = (key.host.clone(), key.session.clone());
        chip(format!("port-chip:{block}:{port}"), local.is_some())
            .tooltip(super::history_tip::text(tip))
            .on_press(cx.listener(move |this, _, _, cx| {
                this.open_port(&host, &session, port, None, true, cx);
            }))
            .child(format!("⇄ {port}")) // no-i18n: símbolo + porta
    }
}

/// A pílula do chip, no jeito do chip do git.
fn chip(id: String, lit: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(SharedString::from(id))
        .flex_none()
        .h(px(22.0))
        .px(px(8.0))
        .flex()
        .items_center()
        .rounded(px(theme::PILL_RADIUS))
        .text_size(px(12.0))
        .map(|d| {
            if lit {
                d.bg(theme::color(ACCENT))
                    .text_color(theme::solid(0xFF_FFFF))
            } else {
                d.bg(theme::color(GROUP_BG))
                    .text_color(theme::color(TEXT_DIM))
                    .hover(|s| s.bg(theme::color(HOVER)))
            }
        })
        // Sem isso o cabeçalho arrastaria a janela ou o painel.
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
