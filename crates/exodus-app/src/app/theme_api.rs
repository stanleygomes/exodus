//! Os pedidos de tema da API (`exodus theme list|set`): o catálogo que a
//! janela carregou (prova de que um tema gravado em `themes/` entrou) e a
//! troca do tema em uso, gravada no `config.toml` como pela janela.

use exodus_cli::protocol::ApiError;
use exodus_core::config::ThemeMode;
use gpui::Context;
use serde_json::{Value, json};

use super::Root;
use crate::settings::edit::{Edit, apply};
use crate::settings::live::LiveConfig;

impl Root {
    /// `themes`: `{mode, light, dark, in_use, dir, themes}`.
    pub(super) fn api_themes(&self, cx: &Context<Self>) -> Value {
        themes_json(self.live.read(cx))
    }

    /// `set_theme`: o tema no lado dele; `show` troca o modo para ele.
    pub(super) fn api_set_theme(
        &self,
        name: &str,
        show: bool,
        cx: &mut Context<Self>,
    ) -> Result<Value, ApiError> {
        self.live.update(cx, |live, cx| {
            if find_dark(live, name).is_none() {
                // Gravado agora: o vigia da pasta pode não ter relido.
                live.reload_themes(cx);
            }
            let dark = find_dark(live, name).ok_or_else(|| {
                ApiError::failed(format!("unknown theme: {name} (see exodus theme list)")) // no-i18n: protocolo
            })?;
            let edit = match (show, dark) {
                (true, _) => Edit::ShowTheme(name.to_owned(), dark),
                (false, true) => Edit::DarkTheme(name.to_owned()),
                (false, false) => Edit::LightTheme(name.to_owned()),
            };
            live.edit(|c| apply(&edit, c), cx);
            Ok(json!({
                "name": name,
                "side": side(dark),
                "in_use": live.look().theme.name,
            }))
        })
    }
}

fn find_dark(live: &LiveConfig, name: &str) -> Option<bool> {
    live.catalog()
        .all()
        .iter()
        .find(|t| t.name == name)
        .map(crate::settings::themes::TermTheme::is_dark)
}

const fn side(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

fn themes_json(live: &LiveConfig) -> Value {
    let a = &live.config().appearance;
    let mode = match a.mode {
        ThemeMode::Auto => "auto",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    };
    let themes: Vec<Value> = live
        .catalog()
        .all()
        .iter()
        .map(|t| json!({ "name": t.name, "dark": t.is_dark(), "builtin": !t.imported }))
        .collect();
    let dir = live
        .store()
        .paths()
        .map(|p| p.themes_dir().to_string_lossy().into_owned());
    json!({
        "mode": mode,
        "light": a.light_theme,
        "dark": a.dark_theme,
        "in_use": live.look().theme.name,
        "dir": dir,
        "themes": themes,
    })
}
