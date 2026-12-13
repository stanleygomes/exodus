//! Terminal: fonte (lista das mono instaladas), tamanho com prévia ao
//! vivo, formato do cursor e piscar.

use crate::press::Press;
use exodus_core::config::CursorStyle;
use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, rgb,
};

use super::SettingsWindow;
use crate::app::theme::{self, HOVER, SELECTED};
use crate::settings::edit::Edit;
use crate::settings::live::AutoMono;
use crate::settings::look::{AUTO_FAMILY, Look};
use crate::settings::themes::to_u32;
use crate::settings::widgets::{card, row, section, segmented, stepper, toggle};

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

impl SettingsWindow {
    pub(super) fn terminal_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let live = self.live.read(cx);
        let t = live.config().terminal.clone();
        let look = live.look();
        let size = stepper(
            "font-size",
            format!("{} px", t.font_size),
            self.on(Edit::FontSize(-1.0), cx),
            self.on(Edit::FontSize(1.0), cx),
        );
        let cursor = segmented(
            "cursor",
            [
                (CursorStyle::Block, t!("settings.terminal.block")),
                (CursorStyle::Bar, t!("settings.terminal.bar")),
                (CursorStyle::Underline, t!("settings.terminal.underline")),
            ]
            .into_iter()
            .map(|(s, l)| (l, t.cursor_style == s, self.on(Edit::Cursor(s), cx)))
            .collect(),
        );
        let blink = toggle(
            "blink",
            t.cursor_blink,
            self.on(Edit::Blink(!t.cursor_blink), cx),
        );
        let auto = cx
            .try_global::<AutoMono>()
            .map_or_else(|| "DejaVu Sans Mono".into(), |m| m.0.clone()); // no-i18n: fonte
        let sample = sample(&look, &auto);
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.terminal.section_font")))
            .child(card(vec![
                row(t!("settings.terminal.size"), None, size),
                div().p(px(10.0)).child(sample).into_any_element(),
            ]))
            .child(section(t!("settings.terminal.section_family")))
            .child(self.font_list(&t.font_family, cx))
            .child(section(t!("settings.terminal.section_cursor")))
            .child(card(vec![
                row(
                    t!("settings.terminal.shape"),
                    Some(t!("settings.terminal.shape_hint").into()),
                    cursor,
                ),
                row(
                    t!("settings.terminal.blink"),
                    Some(t!("settings.terminal.blink_hint").into()),
                    blink,
                ),
            ]))
            .into_any_element()
    }

    fn font_list(&self, current: &str, cx: &mut Context<Self>) -> AnyElement {
        let names = std::iter::once(AUTO_FAMILY.to_owned()).chain(self.fonts.iter().cloned());
        let mut list = div()
            .id("fonts")
            .max_h(px(180.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(4.0));
        for (i, name) in names.enumerate() {
            let on = name == current;
            let label = if name == AUTO_FAMILY {
                t!("settings.terminal.auto_font").to_owned()
            } else {
                name.clone()
            };
            list = list.child(
                div()
                    .id(ElementId::NamedInteger("font".into(), i as u64))
                    .h(px(28.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .rounded(px(6.0))
                    .when(on, |d| d.bg(theme::color(SELECTED)))
                    .when(!on, |d| d.hover(|s| s.bg(theme::color(HOVER))))
                    .on_press(self.on(Edit::FontFamily(name), cx))
                    .child(label),
            );
        }
        card(vec![list.into_any_element()]).into_any_element()
    }
}
