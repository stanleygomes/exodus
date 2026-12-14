//! Sobre: o logo, o nome e a versão em destaque no topo (dono,
//! 2026-12-14), depois licença, código e arquivos.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Image, ImageFormat, IntoElement, ParentElement, Styled, div,
    img, px,
};

use super::SettingsWindow;
use crate::settings::widgets::{card, dim, row, section, small_button};

/// O ícone do app (o mesmo do `.desktop`), colorido: vai por `img()`,
/// porque `svg()` pinta numa cor só.
static LOGO: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!(
            "../../../../../assets/linux/icons/hicolor/scalable/apps/dev.exodus.Exodus.svg"
        )
        .to_vec(),
    ))
});

/// Logo, nome e versão no meio, como o Sobre do Mac.
fn hero(version: String) -> impl IntoElement {
    div()
        .pt(px(8.0))
        .pb(px(10.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.0))
        .child(img(LOGO.clone()).size(px(88.0)))
        .child(
            div()
                .text_size(px(22.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child("Exodus"), // no-i18n: nome do app
        )
        .child(dim(version))
        .child(dim(t!("settings.about.tagline")))
}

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
            .child(hero(t!(
                "settings.about.version_line",
                version = version,
                commit = commit
            )))
            .child(card(vec![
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
            .into_any_element()
    }
}
