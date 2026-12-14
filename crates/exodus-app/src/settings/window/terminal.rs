//! Terminal: fonte (lista das mono instaladas) e tamanho com prévia ao
//! vivo. O cursor (formato e piscar) saiu da tela por enquanto (dono,
//! 2026-12-14); `[terminal] cursor_style` e `cursor_blink` seguem no
//! config.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, rgb,
};

use super::SettingsWindow;
use crate::app::theme;
use crate::settings::edit::Edit;
use crate::settings::live::AutoMono;
use crate::settings::look::{AUTO_FAMILY, Look};
use crate::settings::slider::slider;
use crate::settings::themes::to_u32;
use crate::settings::widgets::{card, choice, dim, section};

/// Prévia ao vivo: o tema e a fonte em uso (`monospace` = a mono que a
/// casca detectou, a mesma do terminal).
fn sample(look: &Look, auto: &str) -> gpui::Div {
    let family = if look.family == AUTO_FAMILY {
        auto.to_owned()
    } else {
        look.family.clone()
    };
    div()
        .p(px(12.0))
        .rounded(px(theme::PILL_RADIUS))
        .bg(rgb(to_u32(look.theme.background)))
        .text_color(rgb(to_u32(look.theme.foreground)))
        .font_family(family)
        .text_size(px(look.size))
        .child(t!("settings.terminal.preview"))
}

/// Faixa do slider de tamanho (o config aceita 6–72; à mão, fora dela,
/// a bolinha fica na ponta).
const SIZES: (u8, u8) = (10, 24);

impl SettingsWindow {
    pub(super) fn terminal_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let live = self.live.read(cx);
        let t = live.config().terminal.clone();
        let look = live.look();
        let auto = cx
            .try_global::<AutoMono>()
            .map_or_else(|| "DejaVu Sans Mono".into(), |m| m.0.clone()); // no-i18n: fonte
        let sample = sample(&look, &auto);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let at = (t.font_size.round() as usize).saturating_sub(usize::from(SIZES.0));
        let steps = usize::from(SIZES.1 - SIZES.0) + 1;
        #[allow(clippy::cast_precision_loss)]
        let pick = self.pick(|i| Edit::SetFontSize((usize::from(SIZES.0) + i) as f64));
        let size = div()
            .px(px(12.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .child(div().flex_1().child(t!("settings.terminal.size")))
                    .child(dim(format!("{} px", t.font_size))),
            )
            .child(slider(
                "font-size",
                (steps, at),
                ("A".into(), "A".into()),
                pick,
            )); // no-i18n: letra da ponta
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.terminal.section_font")))
            .child(card(vec![
                size.into_any_element(),
                div().p(px(10.0)).child(sample).into_any_element(),
            ]))
            .child(section(t!("settings.terminal.section_family")))
            .child(self.font_list(&t.font_family, &auto, cx))
            .into_any_element()
    }

    /// As fontes como lista com ✓, cada nome escrito nela mesma.
    fn font_list(&self, current: &str, auto: &str, cx: &mut Context<Self>) -> AnyElement {
        let names = std::iter::once(AUTO_FAMILY.to_owned()).chain(self.fonts.iter().cloned());
        let mut list = div()
            .id("fonts")
            .max_h(px(260.0))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        for (i, name) in names.enumerate() {
            let on = name == current;
            let (label, family) = if name == AUTO_FAMILY {
                (
                    t!("settings.terminal.auto_font").to_owned(),
                    auto.to_owned(),
                )
            } else {
                (name.clone(), name.clone())
            };
            let id = ElementId::NamedInteger("font".into(), i as u64);
            let detail = (name == AUTO_FAMILY).then(|| auto.to_owned());
            list = list.child(div().font_family(family).child(choice(
                id,
                label,
                detail,
                on,
                self.on(Edit::FontFamily(name), cx),
            )));
        }
        card(vec![list.into_any_element()]).into_any_element()
    }
}
