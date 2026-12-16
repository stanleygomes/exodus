//! Sobre: o logo, o nome e a versão em destaque no topo (dono,
//! 2026-12-14), depois licença, código e arquivos.

use std::sync::Arc;

use gpui::{
    AnyElement, ClickEvent, Context, Image, ImageFormat, IntoElement, ParentElement, Styled, div,
    img, px,
};

use super::SettingsWindow;
use crate::settings::widgets::{card, dim, row, small_button};

/// Tamanho do ícone na tela.
const LOGO_SIZE: f32 = 88.0;

/// O ícone do app (o mesmo do `.desktop`), colorido: vai por `img()`,
/// porque `svg()` pinta numa cor só. O GPUI rasteriza o SVG no tamanho
/// declarado nele (1024) e encolhe na GPU, o que serrilhava as bordas
/// (dono, 2026-12-16): aqui ele declara o tamanho em que aparece.
static LOGO: std::sync::LazyLock<Arc<Image>> = std::sync::LazyLock::new(|| {
    let svg = include_str!(
        "../../../../../assets/linux/icons/hicolor/scalable/apps/dev.exodus.Exodus.svg"
    );
    let size = format!(r#"width="{LOGO_SIZE}" height="{LOGO_SIZE}""#);
    let svg = svg.replacen(r#"width="1024" height="1024""#, &size, 1);
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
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
        .child(img(LOGO.clone()).size(px(LOGO_SIZE)))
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
            .into_any_element()
    }
}
