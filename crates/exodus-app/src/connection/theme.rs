//! Tema do stream (`#RRGGBB` em texto) → tema do motor (`Rgb`).
//!
//! A conversão mora aqui porque `exodus-proto` e `exodus-term` não se
//! conhecem.

use exodus_term::{Rgb, Theme};

/// Converte o tema do Rex. Cor inválida = cor embutida (ignorada).
#[must_use]
pub fn to_term_theme(theme: &exodus_proto::Theme) -> Theme {
    let color = |c: &Option<String>| c.as_deref().and_then(parse_hex);
    Theme {
        foreground: color(&theme.foreground),
        background: color(&theme.background),
        cursor: color(&theme.cursor),
        palette: theme
            .palette
            .iter()
            .filter_map(|e| parse_palette_entry(e))
            .collect(),
    }
}

/// `RRGGBB` ou `#RRGGBB`.
#[must_use]
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Rgb::new(channel(0)?, channel(2)?, channel(4)?))
}

/// `index=RRGGBB` (índice 0..=255).
#[must_use]
pub fn parse_palette_entry(s: &str) -> Option<(u8, Rgb)> {
    let (index, color) = s.split_once('=')?;
    Some((index.trim().parse().ok()?, parse_hex(color.trim())?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converte_cores_e_paleta() {
        let theme = exodus_proto::Theme {
            foreground: Some("#ffffff".into()),
            background: Some("101010".into()),
            cursor: Some("lixo".into()),
            palette: vec!["1=ff0000".into(), "300=00ff00".into(), "2=#00ff00".into()],
            scheme: None,
        };
        let t = to_term_theme(&theme);
        assert_eq!(t.foreground, Some(Rgb::new(255, 255, 255)));
        assert_eq!(t.background, Some(Rgb::new(16, 16, 16)));
        assert_eq!(t.cursor, None);
        assert_eq!(
            t.palette,
            vec![(1, Rgb::new(255, 0, 0)), (2, Rgb::new(0, 255, 0))]
        );
    }
}
