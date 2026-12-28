//! Escolha da página e o que vale para todas: os avisos do `config.toml`
//! no topo (discretos, só quando há algum) e a lista de fontes mono.

use std::process::Command;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use super::{Page, SettingsWindow, WARN};
use crate::app::theme;
use crate::i18n::core_text;
use crate::settings::widgets::{card, dim, row};

impl SettingsWindow {
    /// O conteúdo da página escolhida.
    pub(super) fn page_body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let page = match self.page {
            Page::Hosts => self.hosts_page(cx),
            Page::Appearance => self.appearance_page(cx),
            Page::Language => self.language_page(cx),
            Page::Terminal => self.terminal_page(cx),
            Page::Tabs => self.tabs_page(cx),
            Page::Power => self.power_page(cx),
            Page::Notifications => self.notifications_page(cx),
            Page::Shortcuts => self.shortcuts_page(cx),
            Page::Agents => self.agents_page(cx),
            Page::Moses => self.moses_page(cx),
            Page::Files => self.files_page(cx),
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
        let mut lines: Vec<String> = store.warnings().iter().map(core_text::warning).collect();
        if let Some(e) = store.save_error() {
            lines.push(t!("settings.not_saved", error = e));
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
                .child(dim(t!("settings.warnings_title")))
                .child(div().pt(px(6.0)).child(card(rows)))
                .into_any_element(),
        )
    }
}

/// Famílias mono instaladas (fontconfig), sem repetição, em ordem. Só
/// fontes de texto: o fontconfig marca como "mono" também emoji colorido
/// e escritas de símbolos (Noto Color Emoji, SignWriting), que não servem
/// de fonte de terminal; pede cobertura do latim e nada de cor.
#[must_use]
pub fn mono_families() -> Vec<String> {
    let Ok(out) = Command::new("fc-list")
        .args([":spacing=mono:lang=en:color=False", "family"])
        .output()
    else {
        return Vec::new();
    };
    parse_families(&String::from_utf8_lossy(&out.stdout))
}

/// A saída do `fc-list … family` como lista de famílias de texto.
fn parse_families(out: &str) -> Vec<String> {
    let mut names: Vec<String> = out
        .lines()
        .filter_map(|l| l.split(',').next())
        .map(|f| f.trim().to_owned())
        .filter(|f| !f.is_empty() && !is_symbol_font(f))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Nome de fonte de emoji ou símbolos (rede de segurança se o fontconfig
/// não filtrar).
fn is_symbol_font(family: &str) -> bool {
    let f = family.to_lowercase();
    ["emoji", "symbol", "signwriting", "dingbat", "icons"]
        .iter()
        .any(|w| f.contains(w))
}

#[cfg(test)]
mod tests {
    use super::parse_families;

    #[test]
    fn lista_de_fontes_so_tem_mono_de_texto() {
        let out = "JetBrains Mono\nJetBrains Mono,JetBrains Mono Thin\n\
                   Noto Color Emoji\nNoto Sans SignWriting,Noto Sans SignWrit\n\
                   DejaVu Sans Mono\n";
        assert_eq!(parse_families(out), ["DejaVu Sans Mono", "JetBrains Mono"]);
    }
}
