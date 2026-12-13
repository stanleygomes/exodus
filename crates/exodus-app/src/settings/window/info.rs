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
            "Abrir",
            Box::new(cx.listener(|_, _: &ClickEvent, _, cx| cx.open_url(REPO))),
        );
        div()
            .flex()
            .flex_col()
            .child(section("Exodus"))
            .child(card(vec![
                row(
                    "Versão",
                    None,
                    dim(SharedString::from(format!("{version} ({commit})"))).into_any_element(),
                ),
                row("Licença", None, dim("MIT").into_any_element()),
                row("Código", Some(REPO.to_owned()), open),
            ]))
            .child(section("Arquivos"))
            .child(card(vec![
                row(
                    "Configurações",
                    Some(config),
                    dim("só o que difere do padrão").into_any_element(),
                ),
                row(
                    "Temas",
                    Some("~/.config/exodus/themes/ (formato do Ghostty)".into()),
                    div().into_any_element(),
                ),
            ]))
            .child(
                div()
                    .pt(px(12.0))
                    .child(dim("Client Linux independente do Rex Personal Server.")),
            )
            .into_any_element()
    }
}
