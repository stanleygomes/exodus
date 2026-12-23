//! Cartão do modo, como Ajustes › Aparência do iOS (dono, 2026-12-14):
//! duas miniaturas da janela (Claro e Escuro, nas cores do tema escolhido
//! de cada lado), o nome e a bolinha de seleção embaixo; uma linha
//! Automático com chave. Clicar numa miniatura fixa aquele modo.

use crate::press::Press;
use exodus_core::config::ThemeMode;
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder, px, rgb,
};

use super::SettingsWindow;
use crate::app::theme::{self, ACCENT, BORDER, WINDOW_BG};
use crate::settings::edit::Edit;
use crate::settings::themes::{TermTheme, to_u32};
use crate::settings::widgets::{card, radio, row, toggle};

/// Fundo da lateral claro padrão (o token "fundo janela" no claro).
const LIGHT_SIDEBAR: u32 = 0xec_ecee; // no-theme: prévia do modo claro

impl SettingsWindow {
    /// O cartão: miniaturas + Automático. `showing_dark` = o lado em uso.
    pub(super) fn mode_card(
        &self,
        mode: ThemeMode,
        (light, dark): (&TermTheme, &TermTheme),
        showing_dark: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let tiles = div()
            .py(px(16.0))
            .flex()
            .flex_row()
            .justify_center()
            .gap(px(48.0))
            .child(self.mode_tile(light, false, !showing_dark, cx))
            .child(self.mode_tile(dark, true, showing_dark, cx));
        let auto = mode == ThemeMode::Auto;
        // Desligar o Automático fixa o lado que está na tela.
        let off = if showing_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let switch = toggle(
            "mode-auto",
            auto,
            self.on(Edit::Mode(if auto { off } else { ThemeMode::Auto }), cx),
        );
        card(vec![
            tiles.into_any_element(),
            row(t!("settings.appearance.mode_auto"), None, switch),
        ])
    }

    fn mode_tile(&self, t: &TermTheme, dark: bool, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let (label, mode) = if dark {
            (t!("settings.appearance.mode_dark"), ThemeMode::Dark)
        } else {
            (t!("settings.appearance.mode_light"), ThemeMode::Light)
        };
        div()
            .id(ElementId::Name(label.into()))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .on_press(self.on(Edit::Mode(mode), cx))
            .child(mini_window(t, dark, on))
            .child(div().text_size(px(13.0)).child(label))
            .child(radio(on))
            .into_any_element()
    }
}

/// A janela em miniatura: lateral com três linhas e o cartão do terminal
/// com duas linhas de texto e um prompt no destaque.
fn mini_window(t: &TermTheme, dark: bool, on: bool) -> impl IntoElement {
    let side = t
        .chrome
        .sidebar
        .unwrap_or(if dark { WINDOW_BG } else { LIGHT_SIDEBAR });
    let card_bg = t.chrome.card.unwrap_or(to_u32(t.background));
    let fg = to_u32(t.foreground);
    let line = |w: f32, color: u32, alpha: f32| {
        div()
            .w(px(w))
            .h(px(4.0))
            .rounded_full()
            .bg(theme::with_alpha(color, alpha))
    };
    let pill = |w: f32| line(w, fg, 0.35);
    div()
        .w(px(132.0))
        .h(px(86.0))
        .p(px(5.0))
        .flex()
        .flex_row()
        .gap(px(5.0))
        .rounded(px(10.0))
        .bg(rgb(side))
        .border_1()
        .border_color(theme::color(BORDER))
        .when(on, |d| d.border_2().border_color(theme::color(ACCENT)))
        .child(
            div()
                .w(px(34.0))
                .pt(px(8.0))
                .px(px(3.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(pill(22.0))
                .child(pill(26.0))
                .child(pill(18.0)),
        )
        .child(
            div()
                .flex_1()
                .p(px(7.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .rounded(px(6.0))
                .bg(rgb(card_bg))
                .child(line(48.0, fg, 0.8))
                .child(line(36.0, fg, 0.5))
                .child(line(14.0, t.color(4).map_or(fg, to_u32), 1.0)),
        )
}
