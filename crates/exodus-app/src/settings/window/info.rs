//! Sobre (versão, licença, links, arquivos).

use gpui::{
    AnyElement, ClickEvent, Context, IntoElement, ParentElement, SharedString, Styled, div, px,
};

use super::SettingsWindow;
use crate::settings::widgets::{card, dim, row, section, small_button};

/// Repositório (do `Cargo.toml`).
const REPO: &str = env!("CARGO_PKG_REPOSITORY");

impl SettingsWindow {
    pub(super) fn about_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let version = env!("CARGO_PKG_VERSION");
        let commit = option_env!("EXODUS_COMMIT").unwrap_or("desenvolvimento");
        let config = self
            .live
            .read(cx)
            .store()
            .paths()
            .map_or_else(String::new, |p| {
                crate::path_text::shorten_local(&p.config_file().to_string_lossy(), 2)
            });
        let open = small_button(
            "open-repo",
            t!("settings.about.open"),
            Box::new(cx.listener(|_, _: &ClickEvent, _, cx| cx.open_url(REPO))),
        );
        div()
            .flex()
            .flex_col()
            .child(section("Exodus")) // no-i18n: nome do app
            .child(card(vec![
                row(
                    t!("settings.about.version"),
                    None,
                    dim(SharedString::from(format!("{version} ({commit})"))).into_any_element(),
                ),
                row(
                    t!("settings.about.license"),
                    None,
                    dim("MIT").into_any_element(),
                ),
                row(t!("settings.about.code"), Some(REPO.to_owned()), open),
            ]))
            .child(section(t!("settings.about.section_files")))
            .child(card(vec![
                row(
                    t!("settings.about.settings"),
                    Some(config),
                    dim(t!("settings.about.settings_hint")).into_any_element(),
                ),
                row(
                    t!("settings.about.themes"),
                    Some(t!("settings.about.themes_hint").into()),
                    div().into_any_element(),
                ),
            ]))
            .child(div().pt(px(12.0)).child(dim(t!("settings.about.tagline"))))
            .into_any_element()
    }
}
