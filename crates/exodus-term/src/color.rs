//! Cores e tema do terminal.

use ghostty_vt::style::{Palette, RgbColor};

/// Cor RGB, 8 bits por canal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Vermelho.
    pub r: u8,
    /// Verde.
    pub g: u8,
    /// Azul.
    pub b: u8,
}

impl Rgb {
    /// Cria uma cor a partir dos três canais.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

impl From<RgbColor> for Rgb {
    fn from(c: RgbColor) -> Self {
        Self::new(c.r, c.g, c.b)
    }
}

impl From<Rgb> for RgbColor {
    fn from(c: Rgb) -> Self {
        Self {
            r: c.r,
            g: c.g,
            b: c.b,
        }
    }
}

/// Cores padrão do terminal (o tema é do client, não do servidor).
///
/// Espelha a mensagem `theme` do stream do Rex: cor ausente = a embutida
/// da libghostty-vt; `palette` lista só as entradas trocadas da paleta de
/// 256 cores.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Theme {
    /// Texto padrão.
    pub foreground: Option<Rgb>,
    /// Fundo padrão.
    pub background: Option<Rgb>,
    /// Cor do cursor.
    pub cursor: Option<Rgb>,
    /// Entradas trocadas da paleta: (índice, cor).
    pub palette: Vec<(u8, Rgb)>,
}

impl Theme {
    /// Aplica as trocas do tema sobre a paleta embutida.
    pub(crate) fn palette_over(&self, builtin: &Palette) -> Option<Palette> {
        if self.palette.is_empty() {
            return None;
        }
        let mut palette = *builtin;
        for &(index, color) in &self.palette {
            palette.0[usize::from(index)] = color.into();
        }
        Some(palette)
    }
}
