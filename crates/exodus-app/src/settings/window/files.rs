//! Arquivos (dono, 2026-12-14): o `config.toml`, a pasta de
//! configuração e a de temas num lugar só, cada um com botão de abrir. O
//! `config.toml` abre no editor do Exodus; as pastas, pelo sistema. Embaixo,
//! o que o editor limpa ao salvar (dono, 2026-12-28).

use std::path::PathBuf;

use gpui::{AnyElement, ClickEvent, Context, IntoElement, ParentElement, Styled, div};

use super::SettingsWindow;
use crate::settings::edit::Edit;
use crate::settings::widgets::{card, footnote, row, section, small_button, toggle};
use crate::settings::window::LiveConfig;

/// Caminho encurtado para mostrar (`~/...`).
fn short(path: &std::path::Path) -> String {
    crate::path_text::shorten_local(&path.to_string_lossy(), 3)
}

/// Abre a pasta pelo sistema, criando se ainda não existe.
fn open_dir(dir: PathBuf, cx: &mut gpui::App) {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        tracing::warn!(error = %e, "pasta não criada");
        return;
    }
    cx.open_with_system(&dir);
}

impl SettingsWindow {
    pub(super) fn files_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(paths) = self.live.read(cx).store().paths().cloned() else {
            return div().into_any_element();
        };
        let (config_dir, themes) = (paths.config_dir().to_path_buf(), paths.themes_dir());
        let open_config = small_button(
            "open-config",
            t!("settings.files.open"),
            Box::new(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.live.update(cx, LiveConfig::open_config_file);
            })),
        );
        let dir = config_dir.clone();
        let open_dir_button = small_button(
            "open-config-dir",
            t!("settings.files.open_folder"),
            Box::new(move |_: &ClickEvent, _, cx| open_dir(dir.clone(), cx)),
        );
        let dir = themes.clone();
        let open_themes = small_button(
            "open-themes",
            t!("settings.files.open_folder"),
            Box::new(move |_: &ClickEvent, _, cx| open_dir(dir.clone(), cx)),
        );
        div()
            .flex()
            .flex_col()
            .child(card(vec![
                row(
                    t!("settings.files.config"),
                    Some(short(&paths.config_file())),
                    open_config,
                ),
                row(
                    t!("settings.files.folder"),
                    Some(short(&config_dir)),
                    open_dir_button,
                ),
                row(
                    t!("settings.files.themes"),
                    Some(short(&themes)),
                    open_themes,
                ),
            ]))
            .child(footnote(t!("settings.files.hint")))
            .child(self.on_save_section(cx))
            .into_any_element()
    }

    /// "Ao salvar no editor": espaço do fim das linhas e quebra no fim.
    fn on_save_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let e = self.live.read(cx).config().editor.clone();
        let (trim, last) = (e.trim_trailing_whitespace, e.insert_final_newline);
        div()
            .flex()
            .flex_col()
            .child(section(t!("settings.files.on_save")))
            .child(card(vec![
                row(
                    t!("settings.files.trim"),
                    None,
                    toggle("trim", trim, self.on(Edit::TrimTrailing(!trim), cx)),
                ),
                row(
                    t!("settings.files.final_newline"),
                    None,
                    toggle("final-nl", last, self.on(Edit::FinalNewline(!last), cx)),
                ),
            ]))
            .child(footnote(t!("settings.files.on_save_hint")))
            .into_any_element()
    }
}
