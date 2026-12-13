//! Fonte do terminal: família mono instalada + tamanho (o M7 deixa trocar).

use std::process::Command;

use gpui::{Font, FontFeatures, FontStyle, FontWeight, SharedString};

/// Monos preferidas, na ordem; a primeira instalada vence.
// no-i18n: nomes de fonte.
const PREFERRED: [&str; 6] = [
    "JetBrains Mono",
    "Ubuntu Sans Mono",
    "Cascadia Code",
    "Fira Code",
    "Source Code Pro",
    "DejaVu Sans Mono",
];

/// Tamanho padrão, em pixels lógicos.
pub const DEFAULT_SIZE: f32 = 14.0;
/// Altura da linha = tamanho x fator.
pub const LINE_HEIGHT: f32 = 1.3;

/// Família e tamanho da fonte do terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct TermFont {
    /// Família (nome do fontconfig).
    pub family: SharedString,
    /// Tamanho em pixels lógicos.
    pub size: f32,
}

impl TermFont {
    /// A fonte que a casca passa a cada terminal (`Root::apply_look` →
    /// `TerminalView::set_look`): a do config, `monospace` = `auto_family`,
    /// mais o zoom desta execução.
    #[must_use]
    pub fn for_look(look: &crate::settings::look::Look, auto_family: &str, zoom: f32) -> Self {
        let (family, size) = crate::settings::look::font_for(look, auto_family, zoom);
        Self {
            family: family.into(),
            size,
        }
    }

    /// Primeira mono preferida instalada; senão `fc-match monospace`.
    #[must_use]
    pub fn detect(size: f32) -> Self {
        let installed = fc_families();
        let family = PREFERRED
            .iter()
            .find(|f| installed.iter().any(|i| i == *f))
            .map(|f| (*f).to_owned())
            .or_else(fc_match_monospace)
            .unwrap_or_else(|| "monospace".to_owned());
        tracing::info!(%family, size, "fonte do terminal");
        Self {
            family: family.into(),
            size,
        }
    }

    /// Fonte de um trecho, sem ligaduras (quebrariam a grade).
    #[must_use]
    pub fn font(&self, bold: bool, italic: bool) -> Font {
        Font {
            family: self.family.clone(),
            features: FontFeatures::disable_ligatures(),
            fallbacks: None,
            weight: if bold {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            },
            style: if italic {
                FontStyle::Italic
            } else {
                FontStyle::Normal
            },
        }
    }
}

/// Famílias instaladas segundo o fontconfig (vazio se não rodar).
fn fc_families() -> Vec<String> {
    let Ok(out) = Command::new("fc-list").args([":", "family"]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .flat_map(|l| l.split(','))
        .map(|f| f.trim().to_owned())
        .collect()
}

fn fc_match_monospace() -> Option<String> {
    let out = Command::new("fc-match")
        .args(["monospace", "-f", "%{family[0]}"])
        .output()
        .ok()?;
    let name = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (!name.is_empty()).then_some(name)
}
