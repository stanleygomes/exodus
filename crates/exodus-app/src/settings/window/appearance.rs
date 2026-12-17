//! Aparência: modo Automático/Claro/Escuro, tema claro e escuro (galeria
//! de 3 por linha com prévia `Aa ~/ ▮` + paleta) e o Vidro com a intensidade. Também a
//! página Idioma, que é separada.

use crate::press::Press;
use exodus_core::config::GlassMode;
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder, px, rgb,
};

use super::SettingsWindow;
use crate::app::theme::{self, ACCENT, BORDER, CARD_RADIUS, TEXT, TEXT_DIM};
use crate::i18n::{self, Locale};
use crate::settings::edit::Edit;
use crate::settings::slider::slider;
use crate::settings::themes::{TermTheme, to_u32};
use crate::settings::widgets::{card, choice, dim, footnote, section};

impl SettingsWindow {
    pub(super) fn appearance_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let live = self.live.read(cx);
        let a = live.config().appearance.clone();
        let showing_dark = crate::settings::look::is_dark(a.mode, live.system_dark());
        let system = if live.system_dark() {
            t!("settings.appearance.system_dark")
        } else {
            t!("settings.appearance.system_light")
        };
        let support = live.glass_support().describe();
        let catalog = live.catalog().clone();
        let (light_now, dark_now) = (
            catalog.resolve(&a.light_theme, false),
            catalog.resolve(&a.dark_theme, true),
        );
        let dark: Vec<TermTheme> = catalog.by_darkness(true).cloned().collect();
        let light: Vec<TermTheme> = catalog.by_darkness(false).cloned().collect();
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.appearance.section_mode")))
            .child(self.mode_card(a.mode, (&light_now, &dark_now), showing_dark, cx))
            .child(footnote(t!(
                "settings.appearance.mode_hint",
                system = system
            )))
            .child(section(t!("settings.appearance.section_dark_theme")))
            .child(self.gallery(&dark, &a.dark_theme, (true, showing_dark), cx))
            .child(section(t!("settings.appearance.section_light_theme")))
            .child(self.gallery(&light, &a.light_theme, (false, showing_dark), cx))
            .child(footnote(t!("settings.appearance.themes_hint")))
            .child(section(t!("settings.appearance.section_glass")))
            .child(self.glass_card(a.glass, a.glass_intensity, cx))
            .child(footnote(support))
            .into_any_element()
    }

    /// Página Idioma (dono, 2026-12-14: não é parte da Aparência):
    /// Automático (segue `LANG`) ou um dos catálogos, cada um com o nome
    /// no próprio idioma. Troca ao vivo.
    pub(super) fn language_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.live.read(cx).config().appearance.language.clone();
        div()
            .flex()
            .flex_col()
            .child(self.language_card(&chosen, cx))
            .into_any_element()
    }

    /// Lista com ✓, como Ajustes › Idioma no iOS (dono, 2026-12-14):
    /// Automático (com o idioma do sistema embaixo) e um por catálogo,
    /// cada um no próprio idioma.
    fn language_card(&self, chosen: &str, cx: &mut Context<Self>) -> gpui::Div {
        let current = Locale::resolve(chosen);
        let auto = Locale::from_tag(chosen).is_none();
        let system = t!(
            "settings.appearance.language_hint",
            name = i18n::text_in(Locale::detect(), const { i18n::key("meta.language_name") })
        );
        let mut rows = vec![choice(
            "language-auto",
            t!("settings.appearance.language_auto"),
            Some(system),
            auto,
            self.on(Edit::Language("auto".into()), cx),
        )];
        for (i, l) in Locale::all().enumerate() {
            let name = i18n::text_in(l, const { i18n::key("meta.language_name") });
            let edit = Edit::Language(l.tag().into());
            rows.push(choice(
                ElementId::NamedInteger("language".into(), i as u64),
                name,
                None,
                !auto && l == current,
                self.on(edit, cx),
            ));
        }
        card(rows)
    }

    /// Vidro: Automático / Ligado / Desligado com ✓ e a intensidade no
    /// slider (0–20, de 2 em 2).
    fn glass_card(&self, mode: GlassMode, intensity: u8, cx: &mut Context<Self>) -> gpui::Div {
        let mut rows: Vec<AnyElement> = [
            (GlassMode::Auto, t!("settings.appearance.mode_auto")),
            (GlassMode::On, t!("settings.appearance.glass_on")),
            (GlassMode::Off, t!("settings.appearance.glass_off")),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (m, l))| {
            let id = ElementId::NamedInteger("glass".into(), i as u64);
            choice(id, l, None, mode == m, self.on(Edit::Glass(m), cx))
        })
        .collect();
        #[allow(clippy::cast_possible_truncation)]
        let pick = self.pick(|i| Edit::SetGlassIntensity((i * 2) as u8));
        let step = usize::from(intensity.min(20) / 2);
        rows.push(
            div()
                .px(px(12.0))
                .py(px(10.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(t!("settings.appearance.intensity"))
                .child(slider(
                    "glass-intensity",
                    (11, step),
                    ("0".into(), "20".into()),
                    pick,
                ))
                .child(dim(t!("settings.appearance.intensity_hint")))
                .into_any_element(),
        );
        card(rows)
    }

    /// Galeria de 3 por linha (como no Rex do celular): a escolhida ganha
    /// o anel de destaque em volta e o nome aceso.
    fn gallery(
        &self,
        themes: &[TermTheme],
        chosen: &str,
        (dark, showing_dark): (bool, bool),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let side = if dark { "dark" } else { "light" };
        let mut grid = div().flex().flex_col().gap(px(14.0));
        for (r, row) in themes.chunks(PER_ROW).enumerate() {
            let mut line = div().flex().flex_row().gap(px(12.0));
            for (c, t) in row.iter().enumerate() {
                // Do lado que não está na tela, o clique também fixa o modo
                // nesse lado: senão nada mudaria à vista.
                let edit = if dark != showing_dark {
                    Edit::ShowTheme(t.name.clone(), dark)
                } else if dark {
                    Edit::DarkTheme(t.name.clone())
                } else {
                    Edit::LightTheme(t.name.clone())
                };
                let id = ElementId::NamedInteger(side.into(), (r * PER_ROW + c) as u64);
                let on = t.name == chosen;
                line = line.child(
                    div()
                        .id(id)
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .items_center()
                        .on_press(self.on(edit, cx))
                        .child(preview(t, on))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme::color(if on { TEXT } else { TEXT_DIM }))
                                .child(t.name.clone()),
                        ),
                );
            }
            // A última linha incompleta guarda o lugar das que faltam.
            for _ in row.len()..PER_ROW {
                line = line.child(div().flex_1());
            }
            grid = grid.child(line);
        }
        grid
    }
}

/// Temas por linha da galeria.
const PER_ROW: usize = 3;

/// Mistura `b` sobre `a` (0xRRGGBB) na proporção `t`.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |v: u32, s: u32| ((v >> s) & 0xff) as f32;
    let one = |s: u32| {
        let v = ch(a, s) + (ch(b, s) - ch(a, s)) * t;
        (v.round().clamp(0.0, 255.0) as u32) << s
    };
    one(16) | one(8) | one(0)
}

/// Miniatura: fundo do tema, `Aa`, `~/` num chip, o cursor e a paleta
/// normal (0–7) em bolinhas sobrepostas. Escolhida: anel de destaque
/// separado do cartão (a borda transparente guarda o lugar nas outras).
fn preview(t: &TermTheme, chosen: bool) -> gpui::Div {
    let bg = to_u32(t.background);
    let fg = to_u32(t.foreground);
    let color = |i: u8| t.color(i).map_or(fg, to_u32);
    let dots = div()
        .flex()
        .flex_row()
        .pl(px(6.0))
        .children((0..=7).map(|i| {
            div()
                .size(px(20.0))
                .ml(px(-6.0))
                .rounded_full()
                .border_2()
                .border_color(rgb(bg))
                .bg(rgb(color(i)))
        }));
    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(div().text_size(px(20.0)).text_color(rgb(fg)).child("Aa"))
        .child(
            div()
                .px(px(5.0))
                .rounded(px(5.0))
                .bg(rgb(mix(bg, color(4), 0.3)))
                .text_size(px(13.0))
                .text_color(rgb(fg))
                .child("~/"),
        )
        .child(
            div()
                .w(px(8.0))
                .h(px(20.0))
                .rounded(px(3.0))
                .bg(rgb(t.cursor.map_or(fg, to_u32))),
        );
    let card = div()
        .w_full()
        .h(px(84.0))
        .p(px(10.0))
        .flex()
        .flex_col()
        .justify_between()
        .rounded(px(CARD_RADIUS))
        .bg(rgb(bg))
        .border_1()
        .border_color(theme::color(BORDER))
        .child(head)
        .child(dots);
    div()
        .w_full()
        .p(px(3.0))
        .rounded(px(CARD_RADIUS + 4.0))
        .border_2()
        .border_color(gpui::transparent_black())
        .when(chosen, |d| d.border_color(theme::color(ACCENT)))
        .child(card)
}
