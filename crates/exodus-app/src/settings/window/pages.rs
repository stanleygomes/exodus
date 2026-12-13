//! Escolha da página e o que vale para todas: os avisos do `config.toml`
//! no topo (discretos, só quando há algum) e a lista de fontes mono.

use std::process::Command;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use super::{Page, SettingsWindow, WARN};
use crate::app::theme;
use crate::settings::widgets::{card, dim, row};

impl SettingsWindow {
    /// O conteúdo da página escolhida.
    pub(super) fn page_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let page = match self.page {
            Page::Hosts => self.hosts_page(cx),
            Page::Appearance => self.appearance_page(cx),
            Page::Terminal => self.terminal_page(cx),
            Page::Tabs => self.tabs_page(cx),
            Page::Power => self.power_page(cx),
            Page::Notifications => self.notifications_page(cx),
            Page::Shortcuts => self.shortcuts_page(cx),
            Page::About => self.about_page(cx),
        };
        div()
            .flex()
            .flex_col()
            .children(self.warnings_card(cx))
            .child(page)
            .into_any_element()
    }

    /// Avisos do arquivo (campo inválido, TOML quebrado, gravação que
    /// falhou). Os do `[keybindings]` ficam na tela Atalhos.
    fn warnings_card(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let store = self.live.read(cx).store();
        let mut lines: Vec<String> = store.warnings().iter().map(ToString::to_string).collect();
        if let Some(e) = store.save_error() {
            lines.push(format!("não gravado: {e}"));
        }
        if lines.is_empty() {
            return None;
        }
        let rows = lines
            .into_iter()
            .map(|l| {
                row(
                    l,
                    None,
                    div()
                        .size(px(8.0))
                        .rounded_full()
                        .bg(theme::color(WARN))
                        .into_any_element(),
                )
            })
            .collect();
        Some(
            div()
                .pt(px(8.0))
                .child(dim("Avisos do config.toml (o resto vale normalmente)"))
                .child(div().pt(px(6.0)).child(card(rows)))
                .into_any_element(),
        )
    }
}

/// Famílias mono instaladas (fontconfig), sem repetição, em ordem.
#[must_use]
pub fn mono_families() -> Vec<String> {
    let Ok(out) = Command::new("fc-list")
        .args([":spacing=mono", "family"])
        .output()
    else {
        return Vec::new();
    };
    let mut names: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split(',').next())
        .map(|f| f.trim().to_owned())
        .filter(|f| !f.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names
}
