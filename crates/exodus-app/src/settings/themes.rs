//! Temas do terminal: um claro e um escuro embutidos (paletas nossas) e os
//! arquivos de `~/.config/exodus/themes/` no **formato do Ghostty**
//! (PLAN §7.1: importar tema sem inventar editor).
//!
//! Formato (texto, uma chave por linha, `#` comenta):
//!
//! ```text
//! background = #1d1f21
//! foreground = c5c8c6
//! cursor-color = #c5c8c6
//! palette = 0=#1d1f21
//! palette = 1=#cc6666
//! ```
//!
//! A casca (lateral, cartão, texto) também sai do tema, pelas chaves
//! `exodus-*` (ver `app::theme::chrome`): um tema novo é só um arquivo com
//! parâmetros. Exemplo (o embutido Slate):
//!
//! ```text
//! exodus-sidebar = #272a32
//! exodus-selected = #373a41
//! exodus-text-dim = #a0a4a9
//! ```
//!
//! O nome do tema é o nome do arquivo. Chave desconhecida é ignorada
//! (os temas do Ghostty trazem `selection-*`, `cursor-text`...); arquivo
//! sem `background` nem `foreground` não é tema. Claro ou escuro sai da
//! luminância do fundo.

use std::path::Path;

use exodus_term::{Rgb, Theme};

use crate::app::theme::chrome::Chrome;

use crate::connection::parse_hex;

pub mod check;
mod dracula;
mod noemi;
pub use dracula::{DRACULA, dracula};
pub use noemi::{NOEMI, NOEMI_LIGHT, noemi, noemi_light};

/// Nome do tema escuro embutido (padrão do `config.toml`).
pub const DARK: &str = "Exodus Dark"; // no-i18n: nome de tema
/// Nome do tema claro embutido.
pub const LIGHT: &str = "Exodus Light"; // no-i18n: nome de tema
/// Escuro com a lateral cinza-azulada e o terminal quase preto (dono,
/// 2026-12-14; cores tiradas do print do Rex no iPad).
pub const SLATE: &str = "Slate"; // no-i18n: nome de tema
/// Tamanho máximo de um arquivo de tema (os do Ghostty têm ~1 KB).
const MAX_FILE: u64 = 64 * 1024;

/// Um tema do terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermTheme {
    /// Nome mostrado (o do arquivo, nos importados).
    pub name: String,
    /// Texto padrão.
    pub foreground: Rgb,
    /// Fundo padrão.
    pub background: Rgb,
    /// Cor do cursor (`None` = a do texto).
    pub cursor: Option<Rgb>,
    /// Entradas trocadas da paleta.
    pub palette: Vec<(u8, Rgb)>,
    /// Veio de `themes/` (não embutido).
    pub imported: bool,
    /// Cores da casca (chaves `exodus-*`).
    pub chrome: Chrome,
}

impl TermTheme {
    /// Fundo escuro?
    #[must_use]
    pub fn is_dark(&self) -> bool {
        crate::workspace::icons::luminance(to_u32(self.background)) < 0.18
    }

    /// No formato do motor.
    #[must_use]
    pub fn to_term(&self) -> Theme {
        Theme {
            foreground: Some(self.foreground),
            background: Some(self.background),
            cursor: self.cursor,
            palette: self.palette.clone(),
        }
    }

    /// Cor `index` da paleta (0–15), se o tema a define.
    #[must_use]
    pub fn color(&self, index: u8) -> Option<Rgb> {
        self.palette
            .iter()
            .rev()
            .find(|(i, _)| *i == index)
            .map(|(_, c)| *c)
    }

    /// Lê um tema no formato do Ghostty; `None` se não for um.
    #[must_use]
    pub fn parse_ghostty(name: &str, text: &str) -> Option<Self> {
        let (mut fg, mut bg, mut cursor, mut palette) = (None, None, None, Vec::new());
        let mut chrome = Chrome::default();
        for line in text.lines() {
            let line = line.trim();
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "foreground" => fg = parse_hex(value),
                "background" => bg = parse_hex(value),
                "cursor-color" => cursor = parse_hex(value),
                "palette" => palette.extend(crate::connection::parse_palette_entry(value)),
                k if k.starts_with("exodus-") => {
                    if let Some(c) = parse_hex(value) {
                        chrome.set(k, to_u32(c));
                    }
                }
                _ => {}
            }
        }
        if fg.is_none() && bg.is_none() {
            return None;
        }
        let background = bg.unwrap_or(Rgb::new(0, 0, 0));
        // O cartão acompanha o fundo do terminal, sem faixa de outra cor.
        chrome.card = chrome.card.or(Some(to_u32(background)));
        Some(Self {
            name: name.to_owned(),
            foreground: fg.unwrap_or(Rgb::new(0xff, 0xff, 0xff)),
            background,
            cursor,
            palette,
            imported: true,
            chrome,
        })
    }
}

/// `Rgb` como `0xRRGGBB`.
#[must_use]
pub fn to_u32(c: Rgb) -> u32 {
    (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

fn rgb(hex: u32) -> Rgb {
    Rgb::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn builtin(name: &str, fg: u32, bg: u32, ansi: [u32; 16]) -> TermTheme {
    TermTheme {
        name: name.to_owned(),
        foreground: rgb(fg),
        background: rgb(bg),
        cursor: Some(rgb(fg)),
        palette: (0u8..).zip(ansi.map(rgb)).collect(),
        imported: false,
        chrome: Chrome::default(),
    }
}

/// O escuro embutido: fundo do cartão, cores calmas.
#[must_use]
pub fn exodus_dark() -> TermTheme {
    builtin(
        DARK,
        0xe6_e6e8,
        0x10_1114,
        [
            0x1c_1d22, 0xf0_626b, 0x7c_cf8a, 0xe8_c26e, 0x6a_a5f5, 0xc7_92ea, 0x5f_c9c9, 0xc9_cacf,
            0x5c_5f6a, 0xff_7f86, 0x98_e0a4, 0xf3_d58e, 0x8d_bbff, 0xdc_aaf5, 0x84_dede, 0xf4_f4f6,
        ],
    )
}

/// Slate: os parâmetros da casca deste tema são o exemplo da doc acima.
#[must_use]
pub fn slate() -> TermTheme {
    let mut t = builtin(
        SLATE,
        0xe6_e9f0,
        0x0d_1018,
        [
            0x1f_222b, 0xf0_626b, 0x7c_cf8a, 0xe8_c26e, 0x6a_a5f5, 0xc7_92ea, 0x5f_c9c9, 0xc9_ccd4,
            0x5c_606c, 0xff_7f86, 0x98_e0a4, 0xf3_d58e, 0x8d_bbff, 0xdc_aaf5, 0x84_dede, 0xf4_f7ff,
        ],
    );
    t.chrome = Chrome {
        sidebar: Some(0x27_2a32),
        card: Some(0x0d_1018),
        selected: Some(0x37_3a41),
        text: Some(0xf4_f7ff),
        // O cinza do print (#8c9095) não passa 4,5:1 na aba selecionada.
        text_dim: Some(0xa0_a4a9),
        accent: None,
    };
    t
}

/// O claro embutido: as mesmas famílias de cor, escurecidas para passar
/// contraste sobre fundo claro.
#[must_use]
pub fn exodus_light() -> TermTheme {
    builtin(
        LIGHT,
        0x26_272b,
        0xfb_fbfc,
        [
            0x26_272b, 0xc0_2a35, 0x23_7a33, 0x8a_5c00, 0x1d_4ed8, 0x83_3aa3, 0x0e_6f75, 0x6b_6d74,
            0x4b_4e58, 0xd2_3a45, 0x2f_8f41, 0xa1_6e00, 0x25_63eb, 0x9a_4dbf, 0x14_8a91, 0x8b_8d94,
        ],
    )
}

/// Os temas disponíveis: os embutidos e os de `themes/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    themes: Vec<TermTheme>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            themes: vec![
                exodus_dark(),
                exodus_light(),
                slate(),
                noemi(),
                noemi_light(),
                dracula(),
            ],
        }
    }
}

impl Catalog {
    /// Embutidos + os arquivos de `dir` (pasta ausente = só embutidos).
    /// Arquivo ilegível ou que não é tema fica de fora, com log.
    #[must_use]
    pub fn load(dir: &Path) -> Self {
        let mut catalog = Self::default();
        let Ok(entries) = std::fs::read_dir(dir) else {
            return catalog;
        };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            if let Some(theme) = read_file(&path) {
                catalog.add(theme);
            }
        }
        catalog
    }

    /// Acrescenta (mesmo nome = substitui o importado; embutido fica).
    pub fn add(&mut self, theme: TermTheme) {
        match self.themes.iter_mut().find(|t| t.name == theme.name) {
            Some(t) if t.imported => *t = theme,
            Some(_) => tracing::warn!(name = %theme.name, "tema com nome de um embutido"),
            None => self.themes.push(theme),
        }
    }

    /// Todos, embutidos primeiro.
    #[must_use]
    pub fn all(&self) -> &[TermTheme] {
        &self.themes
    }

    /// Os temas claros ou escuros.
    pub fn by_darkness(&self, dark: bool) -> impl Iterator<Item = &TermTheme> {
        self.themes.iter().filter(move |t| t.is_dark() == dark)
    }

    /// O tema `name`; nome desconhecido = o embutido do lado pedido.
    #[must_use]
    pub fn resolve(&self, name: &str, dark: bool) -> TermTheme {
        self.themes
            .iter()
            .find(|t| t.name == name)
            .cloned()
            .unwrap_or_else(|| if dark { exodus_dark() } else { exodus_light() })
    }
}

fn read_file(path: &Path) -> Option<TermTheme> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if name.starts_with('.') {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let theme = TermTheme::parse_ghostty(name, &text);
    if theme.is_none() {
        tracing::info!(path = %path.display(), "arquivo em themes/ não é tema do Ghostty");
    }
    theme
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_tema_do_ghostty_e_ignora_o_resto() {
        let text = "# comentário\nbackground = 1d1f21\nforeground = #c5c8c6\n\
                    cursor-color = #aabbcc\nselection-background = 373b41\n\
                    palette = 0=#1d1f21\npalette = 9=cc6666\npalette = lixo\n";
        let t = TermTheme::parse_ghostty("Tomorrow Night", text).unwrap();
        assert_eq!(t.background, Rgb::new(0x1d, 0x1f, 0x21));
        assert_eq!(t.foreground, Rgb::new(0xc5, 0xc8, 0xc6));
        assert_eq!(t.cursor, Some(Rgb::new(0xaa, 0xbb, 0xcc)));
        assert_eq!(t.color(9), Some(Rgb::new(0xcc, 0x66, 0x66)));
        assert_eq!(t.palette.len(), 2);
        assert!(t.is_dark() && t.imported);
        assert!(TermTheme::parse_ghostty("x", "font-size = 12\n").is_none());
        // Casca: as chaves exodus-*; o cartão segue o fundo se não disser.
        assert_eq!(t.chrome.card, Some(0x1d_1f21));
        let t = TermTheme::parse_ghostty("y", "background = #000000\nexodus-sidebar = #272a32\n")
            .unwrap();
        assert_eq!(t.chrome.sidebar, Some(0x27_2a32));
    }

    #[test]
    fn embutidos_um_claro_e_um_escuro_com_contraste() {
        let (dark, light) = (exodus_dark(), exodus_light());
        assert!(dark.is_dark() && !light.is_dark() && slate().is_dark());
        assert!(noemi().is_dark() && !noemi_light().is_dark());
        for t in [dark, light, slate(), noemi(), noemi_light(), dracula()] {
            let bg = to_u32(t.background);
            let ratio = crate::app::theme::contrast(to_u32(t.foreground), bg);
            assert!(ratio >= 7.0, "{}: texto {ratio:.2}", t.name);
            // As cores normais (1–6) leem como texto sobre o fundo.
            for i in 1..=6 {
                let c = to_u32(t.color(i).unwrap());
                let r = crate::app::theme::contrast(c, bg);
                assert!(r >= 4.5, "{} cor {i}: {r:.2}", t.name);
            }
        }
    }

    #[test]
    fn catalogo_le_a_pasta_e_resolve_nome_desconhecido() {
        let dir = std::env::temp_dir().join(format!("exodus-themes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Paper"),
            "background = #ffffff\nforeground = #111111\n",
        )
        .unwrap();
        std::fs::write(dir.join("notas.txt"), "nada aqui\n").unwrap();
        std::fs::write(dir.join(DARK), "background = #ff0000\n").unwrap();
        let c = Catalog::load(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        let names: Vec<&str> = c.all().iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            [DARK, LIGHT, SLATE, NOEMI, NOEMI_LIGHT, DRACULA, "Paper"]
        );
        assert_eq!(
            c.resolve(DARK, true),
            exodus_dark(),
            "embutido não é trocado"
        );
        assert_eq!(c.by_darkness(false).count(), 3);
        assert_eq!(c.by_darkness(true).count(), 4);
        assert_eq!(c.resolve("Sumiu", false), exodus_light());
        assert_eq!(c.resolve("Paper", true).name, "Paper");
    }

    #[test]
    fn casca_do_slate_tem_contraste() {
        let c = slate().chrome;
        let (text, dim) = (c.text.unwrap(), c.text_dim.unwrap());
        for bg in [c.sidebar, c.selected, c.card].map(Option::unwrap) {
            let contrast = crate::app::theme::contrast;
            assert!(contrast(text, bg) >= 7.0, "texto sobre {bg:06x}");
            assert!(contrast(dim, bg) >= 4.5, "secundário sobre {bg:06x}");
        }
    }
}
