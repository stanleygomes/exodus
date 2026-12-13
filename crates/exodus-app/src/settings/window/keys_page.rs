//! Atalhos (PLAN §7.5): lista completa agrupada, busca (digitar com a
//! página aberta), marca de personalizado, conflito/entrada inválida e
//! "copiar como TOML" por linha. Mudar é pelo `[keybindings]`.

use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, ElementId, IntoElement, ParentElement, Styled,
    div, prelude::FluentBuilder, px,
};

use super::{SettingsWindow, WARN};
use crate::app::theme::{self, ACCENT, TEXT_DIM};
use crate::settings::shortcuts::{Group, Row, filter, issue_text, rows};
use crate::settings::widgets::{card, dim, row, section, small_button};

impl SettingsWindow {
    pub(super) fn shortcuts_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = self.live.read(cx).store();
        let all = rows(store.keymap());
        let issues: Vec<String> = store.issues().iter().map(issue_text).collect();
        let shown = filter(&all, &self.query);
        let mut page = div()
            .flex()
            .flex_col()
            .child(div().pt(px(10.0)).child(search_box(&self.query)))
            .child(div().pt(px(6.0)).child(dim(
                "Para mudar, copie a linha para o [keybindings] do config.toml \
                 (\"none\" libera a tecla). Todos os padrões: keybindings.reference.toml",
            )));
        if !issues.is_empty() {
            page = page
                .child(section("Problemas no [keybindings]"))
                .child(card(issues.into_iter().map(|t| warn_row(&t)).collect()));
        }
        for group in Group::ALL {
            let mine: Vec<&Row> = shown.iter().copied().filter(|r| r.group == group).collect();
            if mine.is_empty() {
                continue;
            }
            let lines = mine.into_iter().map(|r| self.key_row(r, cx)).collect();
            page = page.child(section(group.title())).child(card(lines));
        }
        if shown.is_empty() {
            page = page.child(div().pt(px(16.0)).child(dim("nenhum atalho encontrado")));
        }
        page.into_any_element()
    }

    fn key_row(&self, r: &Row, cx: &mut Context<Self>) -> AnyElement {
        let toml = r.toml.clone();
        let copy = small_button(
            ElementId::Name(format!("copy-{}-{}", r.action, r.toml).into()),
            "Copiar TOML",
            Box::new(cx.listener(move |_, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(toml.clone()));
            })),
        );
        let key = r.key.clone().unwrap_or_else(|| "sem tecla".to_owned());
        let pill = div()
            .px(px(6.0))
            .py(px(1.0))
            .rounded(px(4.0))
            .bg(theme::color(0xffff_ff10))
            .text_size(px(12.0))
            .when(r.disabled, |d| {
                d.line_through().text_color(theme::color(TEXT_DIM))
            })
            .when(r.key.is_none(), |d| d.text_color(theme::color(TEXT_DIM)))
            .child(key);
        let mut tags = div()
            .flex()
            .flex_row()
            .gap(px(6.0))
            .items_center()
            .child(pill);
        if r.customized {
            tags = tags.child(tag("personalizado", ACCENT));
        }
        if r.disabled {
            tags = tags.child(tag("desligado", 0xffff_ff99));
        }
        let hint = r.conflict.clone().or_else(|| Some(r.action.name()));
        row(
            r.label.clone(),
            hint,
            div()
                .flex()
                .flex_row()
                .gap(px(10.0))
                .items_center()
                .child(tags)
                .child(copy)
                .into_any_element(),
        )
    }
}

fn search_box(query: &str) -> impl IntoElement + use<> {
    let text = if query.is_empty() {
        div()
            .text_color(theme::color(TEXT_DIM))
            .child("Buscar atalhos (digite)")
    } else {
        div().child(format!("{query}▏"))
    };
    div()
        .h(px(32.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .rounded(px(theme::PILL_RADIUS))
        .bg(theme::color(0x0000_0040))
        .border_1()
        .border_color(theme::color(theme::BORDER))
        .child(text)
}

fn tag(text: &'static str, color: u32) -> impl IntoElement {
    div()
        .text_size(px(10.0))
        .text_color(theme::color(color))
        .child(text)
}

fn warn_row(text: &str) -> AnyElement {
    row(
        text.to_owned(),
        None,
        div()
            .size(px(8.0))
            .rounded_full()
            .bg(theme::color(WARN))
            .into_any_element(),
    )
}
