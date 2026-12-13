//! Aparência: modo Automático/Claro/Escuro, tema claro e escuro (galeria
//! com prévia `Aa ~/ ▮` + paleta) e o Vidro com a intensidade.

use exodus_core::config::{GlassMode, ThemeMode};
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, rgb,
};

use super::SettingsWindow;
use crate::app::theme::{self, ACCENT, BORDER};
use crate::settings::edit::{Edit, GLASS_STEP};
use crate::settings::themes::{TermTheme, to_u32};
use crate::settings::widgets::{card, dim, row, section, segmented, stepper};

impl SettingsWindow {
    pub(super) fn appearance_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let live = self.live.read(cx);
        let a = live.config().appearance.clone();
        let system = if live.system_dark() {
            "escuro"
        } else {
            "claro"
        };
        let support = live.glass_support().describe();
        let catalog = live.catalog().clone();
        let mode = segmented(
            "mode",
            [
                (ThemeMode::Auto, "Automático"),
                (ThemeMode::Light, "Claro"),
                (ThemeMode::Dark, "Escuro"),
            ]
            .into_iter()
            .map(|(m, l)| (l, a.mode == m, self.on(Edit::Mode(m), cx)))
            .collect(),
        );
        let dark: Vec<TermTheme> = catalog.by_darkness(true).cloned().collect();
        let light: Vec<TermTheme> = catalog.by_darkness(false).cloned().collect();
        div()
            .flex()
            .flex_col()
            .child(section("Modo"))
            .child(card(vec![row(
                "Aparência",
                Some(format!("Automático segue o sistema (agora: {system})")),
                mode,
            )]))
            .child(section("Tema escuro"))
            .child(self.gallery(&dark, &a.dark_theme, true, cx))
            .child(section("Tema claro"))
            .child(self.gallery(&light, &a.light_theme, false, cx))
            .child(div().pt(px(6.0)).child(dim(
                "Temas do Ghostty: copie o arquivo para ~/.config/exodus/themes/",
            )))
            .child(section("Vidro"))
            .child(self.glass_card(a.glass, a.glass_intensity, support, cx))
            .into_any_element()
    }

    fn glass_card(
        &self,
        mode: GlassMode,
        intensity: u8,
        support: String,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let modes = segmented(
            "glass",
            [
                (GlassMode::Auto, "Automático"),
                (GlassMode::On, "Ligado"),
                (GlassMode::Off, "Desligado"),
            ]
            .into_iter()
            .map(|(m, l)| (l, mode == m, self.on(Edit::Glass(m), cx)))
            .collect(),
        );
        let step = stepper(
            "glass-intensity",
            format!("{intensity}"),
            self.on(Edit::GlassIntensity(-GLASS_STEP), cx),
            self.on(Edit::GlassIntensity(GLASS_STEP), cx),
        );
        card(vec![
            row("Vidro na lateral", Some(support), modes),
            row(
                "Intensidade",
                Some("0 = sólido; o terminal fica sempre opaco".into()),
                step,
            ),
        ])
    }

    fn gallery(
        &self,
        themes: &[TermTheme],
        chosen: &str,
        dark: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let mut grid = div().flex().flex_row().flex_wrap().gap(px(10.0));
        for (i, t) in themes.iter().enumerate() {
            let edit = if dark {
                Edit::DarkTheme(t.name.clone())
            } else {
                Edit::LightTheme(t.name.clone())
            };
            let id = ElementId::NamedInteger(if dark { "dark" } else { "light" }.into(), i as u64);
            grid = grid.child(
                div()
                    .id(id)
                    .w(px(150.0))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .on_click(self.on(edit, cx))
                    .child(preview(t, t.name == chosen))
                    .child(dim(t.name.clone())),
            );
        }
        grid
    }
}

/// Miniatura: fundo do tema, `Aa ~/ ▮` e a paleta normal (1–6).
fn preview(t: &TermTheme, chosen: bool) -> gpui::Div {
    let fg = to_u32(t.foreground);
    let color = |i: u8| t.color(i).map_or(fg, to_u32);
    let strip = div()
        .flex()
        .flex_row()
        .gap(px(3.0))
        .children((1..=6).map(|i| div().size(px(10.0)).rounded(px(2.0)).bg(rgb(color(i)))));
    div()
        .h(px(70.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .justify_between()
        .rounded(px(theme::PILL_RADIUS))
        .bg(rgb(to_u32(t.background)))
        .border_1()
        .border_color(theme::color(BORDER))
        .when(chosen, |d| d.border_2().border_color(theme::color(ACCENT)))
        .child(
            div()
                .flex()
                .flex_row()
                .gap(px(6.0))
                .text_size(px(14.0))
                .child(div().text_color(rgb(fg)).child("Aa"))
                .child(div().text_color(rgb(color(4))).child("~/"))
                .child(
                    div()
                        .text_color(rgb(t.cursor.map_or(fg, to_u32)))
                        .child("▮"),
                ),
        )
        .child(strip)
}
